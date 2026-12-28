//! Starting core and talking to it.

use std::{
    ops::Range,
    path::Path,
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::Duration,
};

use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
};
use serde::{Serialize, de::DeserializeOwned};
use stremio_core::{
    constants::{
        CONTENT_SETTINGS_STORAGE_KEY, DISMISSED_EVENTS_STORAGE_KEY, LIBRARY_RECENT_STORAGE_KEY,
        LIBRARY_STORAGE_KEY, META_RESOURCE_NAME, NOTIFICATIONS_STORAGE_KEY, PROFILE_STORAGE_KEY,
        SEARCH_HISTORY_STORAGE_KEY, STREAM_PRESETS_STORAGE_KEY, STREAMING_SERVER_URLS_STORAGE_KEY,
        STREAMS_STORAGE_KEY,
    },
    models::{
        catalogs_with_extra::Selected,
        ctx::{Ctx, CtxError},
        meta_details,
    },
    runtime::{
        Effects, Env, EnvError, Runtime, RuntimeAction, RuntimeEvent,
        msg::{Action, ActionCatalogsWithExtra, ActionCtx, ActionLoad, Event, Internal, Msg},
    },
    types::{
        addon::{ExtraValue, ResourcePath},
        api::AuthRequest,
        content_settings::ContentSettingsBucket,
        events::DismissedEventsBucket,
        library::LibraryBucket,
        notifications::NotificationsBucket,
        profile::Profile,
        search_history::SearchHistoryBucket,
        server_urls::ServerUrlsBucket,
        stream_presets::StreamPresetsBucket,
        streams::StreamsBucket,
    },
};

use crate::{
    AppModel, DesktopEnv, Field, HostTiming,
    choices::{self, Choices},
    env::Sending,
    watching,
};

/// Core panics when this many events wait to be read, so it's far more than ever will.
const EVENTS: usize = 100_000;

/// Something the screens may want to know.
#[derive(Debug)]
pub enum Change {
    /// These parts of the model are new: read them again.
    State(Vec<Field>),
    Event(Box<Event>),
    /// An addon's answer that was shown from disk turned out to have changed.
    Refreshed,
}

#[derive(Debug)]
pub struct StartError(pub String);

/// What core says went wrong, in words.
pub fn error_text(error: &CtxError) -> String {
    match error {
        CtxError::API(error) => error.message.clone(),
        // What's asked for the account is asked of nobody else.
        CtxError::Env(EnvError::Fetch(why)) => {
            format!("Stremio's own server had trouble. {why}.")
        }
        CtxError::Env(error) => error.message(),
        CtxError::Other(error) => error.message(),
    }
}

/// Core, running.
#[derive(Clone)]
pub struct Bridge {
    runtime: Runtime<DesktopEnv, AppModel>,
    pub(crate) choices: choices::Shared,
    pub(crate) looks: crate::spotlight::Shared,
    /// Whether what was searched for is out of sight, and to be forgotten.
    pub(crate) searches_hidden: Arc<AtomicBool>,
}

impl Bridge {
    /// Starts core on what `folder` holds. Blocks for the few files it reads. Once per process.
    pub fn start(folder: &Path) -> Result<(Self, UnboundedReceiver<Change>), StartError> {
        let (send, changes) = unbounded();
        let started = DesktopEnv::init(folder, send.clone())
            .and_then(|()| DesktopEnv::shared().tokio.block_on(load()));
        let (ctx, choices, recovered) = started.map_err(|error| StartError(error.to_string()))?;
        let (model, mut effects) = AppModel::new(ctx);
        if recovered {
            // Written where the rest is; the next sync takes it to the account.
            let changed = Msg::Internal(Internal::LibraryChanged(false));
            effects = effects.join(Effects::msg(changed));
        }
        // Core spawns through the Env, but its own futures may expect to be inside a runtime.
        let _inside = DesktopEnv::shared().tokio.enter();
        let (runtime, events) = Runtime::new(model, effects.into_iter().collect(), EVENTS);
        DesktopEnv::exec_concurrent(forward(events, send));
        DesktopEnv::exec_concurrent(DesktopEnv::shared().trakt.work());
        let choices = Arc::new(Mutex::new(choices));
        let this = Self {
            runtime,
            choices,
            looks: crate::spotlight::Shared::default(),
            searches_hidden: Arc::default(),
        };
        this.follow_account();
        Ok((this, changes))
    }

    /// Reads the model. Copy out what's needed and let go: core waits meanwhile.
    pub fn read<T>(&self, f: impl FnOnce(&AppModel) -> T) -> T {
        f(&self.runtime.model().expect("core's model"))
    }

    pub fn sign_in(&self, email: &str, password: String) {
        self.act(ActionCtx::Authenticate(AuthRequest::Login {
            email: email.trim().to_owned(),
            password,
            facebook: false,
        }));
    }

    pub fn sign_out(&self) {
        self.forget_searches();
        self.act(ActionCtx::Logout);
    }

    /// Brings the account, its addons and its library up to date. Nothing when signed out.
    pub fn sync(&self) {
        if self.read(|model| model.ctx.profile.auth.is_some()) {
            self.read_account();
            self.act(ActionCtx::PullAddonsFromAPI);
            self.act(ActionCtx::SyncLibraryWithAPI);
        }
    }

    /// Lays Board's rows out; [`Bridge::load_rows`] fills them.
    pub fn open_board(&self) {
        self.load(Field::Board, vec![]);
    }

    pub fn search(&self, query: &str) {
        match query.trim() {
            "" => self.dispatch(Some(Field::Search), Action::Unload),
            query => {
                // Before this one is kept, or it would go with the others.
                self.forget_searches();
                self.load(
                    Field::Search,
                    vec![ExtraValue {
                        name: "search".into(),
                        value: query.into(),
                    }],
                );
            }
        }
    }

    /// Asks for the rows of Board or Search in `rows` that haven't been asked for.
    pub fn load_rows(&self, field: Field, rows: Range<usize>) {
        self.dispatch(
            Some(field),
            Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadRange(rows)),
        );
    }

    /// Asks the addon of Board's `row` for the next page of it.
    pub fn load_more(&self, row: usize) {
        self.dispatch(
            Some(Field::Board),
            Action::CatalogsWithExtra(ActionCatalogsWithExtra::LoadNextPage(row)),
        );
    }

    /// Reads Board's rows again, from what's on disk by now.
    pub fn reload_board(&self, rows: Range<usize>) {
        self.dispatch(Some(Field::Board), Action::Unload);
        self.open_board();
        self.load_rows(Field::Board, rows);
    }

    /// Asks the addons about one title; [`AppModel::details`] has what they say. No streams: those
    /// are asked for apart, and later (see `specs/browse.md`).
    pub fn open_title(&self, kind: &str, id: &str) {
        self.dispatch(
            Some(Field::MetaDetails),
            Action::Load(ActionLoad::MetaDetails(meta_details::Selected {
                meta_path: ResourcePath::without_extra(META_RESOURCE_NAME, kind, id),
                stream_path: None,
                guess_stream: false,
            })),
        );
    }

    /// Asks them once more, also those that had trouble.
    pub fn open_title_again(&self, kind: &str, id: &str) {
        self.dispatch(Some(Field::MetaDetails), Action::Unload);
        self.open_title(kind, id);
    }

    /// How long each addon takes, the slowest first.
    pub fn timings(&self) -> Vec<HostTiming> {
        DesktopEnv::shared().timings.report()
    }

    /// Where work that isn't core's runs too.
    pub fn tokio(&self) -> tokio::runtime::Handle {
        DesktopEnv::shared().tokio.handle().clone()
    }

    /// While it's held, the app waits a moment longer before it quits.
    pub fn sending(&self) -> Sending {
        DesktopEnv::shared().sending()
    }

    /// Whether addons for Trakt hear what's watched. They don't while the app tells Trakt itself:
    /// it would be there twice.
    pub fn tell_trakt_addons(&self, tell: bool) {
        let addons = self.read(|model| {
            let addons = model.ctx.profile.addons.iter();
            addons
                .filter(|addon| {
                    let manifest = &addon.manifest;
                    let words = [&manifest.id, &manifest.name, addon.transport_url.as_str()];
                    words
                        .iter()
                        .any(|word| word.to_lowercase().contains("trakt"))
                })
                .map(|addon| {
                    let link = addon.transport_url.as_str();
                    link.trim_end_matches("manifest.json").to_owned()
                })
                .collect()
        });
        *DesktopEnv::shared().untold.lock().expect("untold") = if tell { vec![] } else { addons };
    }

    /// Something of the app's own, by its name. None if it isn't there or can't be read.
    pub fn stored<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let bytes = DesktopEnv::shared().store.read(name).ok()??;
        serde_json::from_slice(&bytes)
            .inspect_err(|error| tracing::warn!(name, "can't be read: {error}"))
            .ok()
    }

    /// At once. None takes it away.
    pub fn store(&self, name: &str, what: Option<&impl Serialize>) {
        let bytes = what.map(|what| serde_json::to_vec(what).expect("it's plain"));
        if let Err(error) = DesktopEnv::shared().store.write(name, bytes.as_deref()) {
            tracing::warn!(name, "couldn't be written: {error}");
        }
    }

    /// Before the app quits: what core wants written gets written, and what it's sending gets sent.
    pub fn finish(&self) {
        self.forget_searches();
        DesktopEnv::finish(Duration::from_secs(2));
    }

    fn load(&self, field: Field, extra: Vec<ExtraValue>) {
        self.dispatch(
            Some(field),
            Action::Load(ActionLoad::CatalogsWithExtra(Selected {
                r#type: None,
                extra,
            })),
        );
    }

    pub(crate) fn act(&self, action: ActionCtx) {
        self.dispatch(None, Action::Ctx(action));
    }

    pub(crate) fn dispatch(&self, field: Option<Field>, action: Action) {
        self.runtime.dispatch(RuntimeAction { field, action });
    }
}

/// Core's state as it was left, our own beside it, and whether a crash had kept a position from being saved.
async fn load() -> Result<(Ctx, Choices, bool), EnvError> {
    async fn read<T>(key: &str) -> Result<Option<T>, EnvError>
    where
        T: for<'de> serde::Deserialize<'de> + Send + 'static,
    {
        DesktopEnv::get_storage(key).await
    }
    DesktopEnv::migrate_storage_schema().await?;
    let profile: Profile = read(PROFILE_STORAGE_KEY).await?.unwrap_or_default();
    let uid = profile.uid();
    let mut library = LibraryBucket::new(uid.clone(), vec![]);
    for key in [LIBRARY_RECENT_STORAGE_KEY, LIBRARY_STORAGE_KEY] {
        if let Some(bucket) = read(key).await? {
            library.merge_bucket(bucket);
        }
    }
    let recovered = watching::recover(&mut library, read(watching::LEFT).await?);
    let streams = read(STREAMS_STORAGE_KEY).await?;
    let content = read(CONTENT_SETTINGS_STORAGE_KEY).await?;
    let presets = read(STREAM_PRESETS_STORAGE_KEY).await?;
    let servers = read(STREAMING_SERVER_URLS_STORAGE_KEY).await?;
    let notifications = read(NOTIFICATIONS_STORAGE_KEY).await?;
    let searches = read(SEARCH_HISTORY_STORAGE_KEY).await?;
    let dismissed = read(DISMISSED_EVENTS_STORAGE_KEY).await?;
    let ctx = Ctx::new(
        profile,
        library,
        streams.unwrap_or_else(|| StreamsBucket::new(uid.clone())),
        content
            .filter(|bucket: &ContentSettingsBucket| bucket.uid == uid)
            .unwrap_or_else(|| ContentSettingsBucket::new(uid.clone())),
        presets.unwrap_or_else(|| StreamPresetsBucket::new(uid.clone())),
        servers.unwrap_or_else(|| ServerUrlsBucket::new::<DesktopEnv>(uid.clone())),
        notifications
            .unwrap_or_else(|| NotificationsBucket::new::<DesktopEnv>(uid.clone(), vec![])),
        searches.unwrap_or_else(|| SearchHistoryBucket::new(uid.clone())),
        dismissed.unwrap_or_else(|| DismissedEventsBucket::new(uid)),
    );
    let choices = read(choices::CHOICES).await?.unwrap_or_default();
    Ok((ctx, choices, recovered))
}

async fn forward(
    mut events: futures::channel::mpsc::Receiver<RuntimeEvent<DesktopEnv, AppModel>>,
    changes: UnboundedSender<Change>,
) {
    while let Some(event) = events.next().await {
        let change = match event {
            RuntimeEvent::NewState(fields) => Change::State(fields),
            RuntimeEvent::CoreEvent(event) => {
                DesktopEnv::shared().trakt.hear(&event);
                Change::Event(Box::new(event))
            }
        };
        if changes.unbounded_send(change).is_err() {
            return;
        }
    }
}
