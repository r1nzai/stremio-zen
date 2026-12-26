//! The spotlight over Board's rows: a few titles from some of its catalogs, with large pictures.
//! Core asks for the catalogs, and keeps for each profile whether there is one and where it's
//! from. Which titles of them show is worked out here: core leaves out those that a catalog sends
//! without a large picture, and many send none.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use futures::future::join_all;
use stremio_core::{
    constants::META_RESOURCE_NAME,
    models::common::{CatalogPage, Loadable, ResourceError, SPOTLIGHT_CATALOGS_COUNT, board_plan},
    runtime::Env,
    types::{
        addon::{ResourcePath, ResourceRequest, ResourceResponse},
        resource::MetaItemPreview,
    },
};
use url::Url;

use crate::{
    AppModel, Bridge, Change, DesktopEnv, Field, Named, Title,
    arrange::{Entry, tell_apart},
    credits::Links,
    views::{self, row_key},
};

/// As many catalogs as core takes titles from.
pub const FROM: usize = SPOTLIGHT_CATALOGS_COUNT;
/// As many titles as there are at most, and as many of a catalog as are asked about.
const TITLES: usize = 6;
/// The first catalog of each of these, if none was chosen.
const KINDS: [&str; 2] = ["movie", "series"];
/// Longer isn't waited for a title's picture.
const PATIENCE: Duration = Duration::from_secs(10);
/// Then the addons are asked again about a title that had none.
const AGAIN: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, PartialEq)]
pub struct Highlight {
    pub title: Title,
    pub backdrop: Url,
    /// Its name, as a picture.
    pub logo: Option<Url>,
    pub runtime: Option<String>,
    pub genres: Vec<Named>,
    /// On YouTube.
    pub trailer: Option<Url>,
    /// The key of the [`crate::Row`] it's from.
    pub row: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Highlights {
    #[default]
    Off,
    /// Addons are still being asked.
    Waiting,
    /// None if no addon has any with a large picture. What was lacking is said for the log.
    Ready(Vec<Highlight>, String),
}

/// A catalog that the spotlight can be from.
#[derive(Clone, PartialEq)]
pub struct Source {
    /// It has the addon's address in it: neither for the log nor for a control's id.
    key: String,
    request: ResourceRequest,
    pub name: String,
    pub addon: String,
}

/// Why a catalog has nothing for the spotlight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lacks {
    /// Its addon gave no answer.
    Answer,
    Titles,
    Pictures,
}

/// What's known of a title that its catalog has no large picture of.
enum Look {
    Asked,
    Found(Box<MetaItemPreview>),
    /// Since then: nobody has one, or nobody answered.
    None(Instant),
}

/// By [`key`].
#[derive(Default)]
pub(crate) struct Looks(HashMap<(String, String), Look>);

pub(crate) type Shared = Arc<Mutex<Looks>>;

fn key(title: &Title) -> (String, String) {
    (title.kind.clone(), title.key().to_owned())
}

/// One of a catalog's titles, and what the addon that knows it says, if that was needed.
type Found<'a> = (&'a MetaItemPreview, Option<&'a MetaItemPreview>);

enum Has<'a> {
    Waits,
    Titles(Vec<Found<'a>>),
    Not(Lacks),
}

impl Looks {
    /// What `page` has for the spotlight. The titles that have to be asked about for that go into
    /// `ask`. Without `patient` those that are still being asked about are left out.
    fn has<'a>(
        &'a self,
        page: &'a CatalogPage<MetaItemPreview>,
        patient: bool,
        ask: &mut Vec<Title>,
    ) -> Has<'a> {
        let items = match &page.content {
            None | Some(Loadable::Loading) => return Has::Waits,
            Some(Loadable::Err(ResourceError::EmptyContent)) => return Has::Not(Lacks::Titles),
            Some(Loadable::Err(_)) => return Has::Not(Lacks::Answer),
            Some(Loadable::Ready(items)) => items,
        };
        let mut seen = HashSet::new();
        let mut once = items.iter().filter(|item| seen.insert(&item.id));
        let whole: Vec<Found> = once
            .by_ref()
            .filter(|item| item.background.is_some())
            .take(TITLES)
            .map(|item| (item, None))
            .collect();
        if !whole.is_empty() {
            return Has::Titles(whole);
        }
        let mut waits = false;
        let mut found = vec![];
        let mut seen = HashSet::new();
        for item in items
            .iter()
            .filter(|item| seen.insert(&item.id))
            .take(TITLES)
        {
            let title = views::title(item);
            match self.0.get(&key(&title)) {
                Some(Look::Found(more)) => found.push((item, Some(&**more))),
                Some(Look::Asked) => waits = true,
                Some(Look::None(since)) if since.elapsed() < AGAIN => {}
                // Until it's known better, it has none.
                Some(Look::None(_)) => ask.push(title),
                None => {
                    ask.push(title);
                    waits = true;
                }
            }
        }
        if waits && (patient || found.is_empty()) {
            Has::Waits
        } else if found.is_empty() {
            Has::Not(Lacks::Pictures)
        } else {
            Has::Titles(found)
        }
    }
}

/// One of each in turn, and no title twice.
fn mix<'a>(
    mut from: Vec<(&'a ResourceRequest, Vec<Found<'a>>)>,
) -> Vec<(&'a ResourceRequest, Found<'a>)> {
    let mut seen = HashSet::new();
    let mut all = vec![];
    for (_, titles) in &mut from {
        titles.reverse();
    }
    while all.len() < TITLES {
        let before = all.len();
        for (request, titles) in &mut from {
            while let Some(one) = titles.pop() {
                if seen.insert(&one.0.id) {
                    all.push((*request, one));
                    break;
                }
            }
        }
        if all.len() == before {
            break;
        }
    }
    all.truncate(TITLES);
    all
}

impl AppModel {
    pub fn has_spotlight(&self) -> bool {
        self.ctx.profile.settings.board_spotlight.enabled
    }

    /// Whether the catalogs it's from have their row too.
    pub fn repeats_spotlight(&self) -> bool {
        self.ctx.profile.settings.board_spotlight.show_catalog_rows
    }

    /// Whether catalogs were chosen that are there. Core asks for those then, and else for the
    /// first of each of [`KINDS`].
    fn chose_spotlight(&self) -> bool {
        let chosen = &self.ctx.profile.settings.board_spotlight.catalogs;
        let asked = &self.board.spotlight;
        asked.iter().any(|page| chosen.contains(&page.request))
    }

    fn highlights(&self, looks: &Looks, patient: bool, ask: &mut Vec<Title>) -> Highlights {
        if !self.has_spotlight() {
            return Highlights::Off;
        }
        let asked = &self.board.spotlight;
        let mut waits = false;
        let mut lacks = vec![];
        let mut from = vec![];
        let mut take = |page, kind_waits: &mut bool| match looks.has(page, patient, ask) {
            Has::Waits => {
                *kind_waits = true;
                false
            }
            Has::Titles(titles) => {
                from.push((&page.request, titles));
                true
            }
            Has::Not(why) => {
                lacks.push(why);
                false
            }
        };
        if self.chose_spotlight() {
            for page in asked {
                take(page, &mut waits);
            }
        } else {
            // A catalog that has nothing makes way for the next one on Board that was asked for.
            let rows = self.board.catalogs.iter().filter_map(|pages| pages.first());
            let rows = rows.filter(|row| row.content.is_some());
            let rows = rows.filter(|row| !asked.iter().any(|page| page.request == row.request));
            let all: Vec<_> = asked.iter().chain(rows).collect();
            for kind in KINDS {
                for page in all.iter().filter(|page| page.request.path.r#type == kind) {
                    let mut this_waits = false;
                    let has = take(page, &mut this_waits);
                    waits |= this_waits;
                    if has || this_waits && patient {
                        break;
                    }
                }
            }
            let others = |page: &&&CatalogPage<_>| !KINDS.contains(&&*page.request.path.r#type);
            if !waits
                && !all
                    .iter()
                    .any(|page| KINDS.contains(&&*page.request.path.r#type))
            {
                for page in all.iter().filter(others) {
                    if take(page, &mut waits) {
                        break;
                    }
                }
            }
        }
        if waits && (patient || from.is_empty()) {
            return Highlights::Waiting;
        }
        let addons = &self.ctx.profile.addons;
        let all = mix(from).into_iter().filter_map(|(request, (item, more))| {
            let mut title = views::title(item);
            if let Some(more) = more {
                let more = views::title(more);
                title.year = title.year.or(more.year);
                title.rating = title.rating.or(more.rating);
                title.about = title.about.or(more.about);
            }
            // Whoever knows more of it is asked for the rest.
            let more = more.unwrap_or(item);
            Some(Highlight {
                title,
                backdrop: more.background.clone()?,
                logo: more.logo.clone().or_else(|| item.logo.clone()),
                runtime: more.runtime.clone().filter(|text| !text.is_empty()),
                genres: Links::read(&more.links, addons).genres,
                trailer: more.trailer_streams.iter().find_map(views::trailer),
                row: row_key(request),
            })
        });
        let count = |why| lacks.iter().filter(|one| **one == why).count();
        let why = format!(
            "of its catalogs {} gave no answer, {} had no titles and {} no large pictures",
            count(Lacks::Answer),
            count(Lacks::Titles),
            count(Lacks::Pictures),
        );
        Highlights::Ready(all.collect(), why)
    }

    /// Board's catalogs, and the places among them of those that were chosen for the spotlight,
    /// each with what it lacks. None are while core takes the first with films and the first with
    /// series.
    fn spotlight_sources(&self, looks: &Looks) -> (Vec<Source>, Vec<(usize, Option<Lacks>)>) {
        let plan = board_plan(&self.ctx.profile, &self.ctx.content_settings);
        let told: Vec<_> = plan
            .iter()
            .map(|(addon, catalog, _)| {
                let name = catalog.name.clone().unwrap_or_else(|| catalog.id.clone());
                Entry::new(name, addon, catalog)
            })
            .collect();
        let addons = tell_apart(&told);
        let all: Vec<_> = plan
            .into_iter()
            .zip(told)
            .zip(addons)
            .map(|(((_, _, request), told), addon)| Source {
                key: row_key(&request),
                name: told.name,
                addon,
                request,
            })
            .collect();
        let chosen = self.ctx.profile.settings.board_spotlight.catalogs.iter();
        let chosen = chosen.filter_map(|request| {
            let key = row_key(request);
            let place = all.iter().position(|source| source.key == key)?;
            let mut pages = self.board.spotlight.iter();
            let page = pages.find(|page| page.request == *request);
            let lacks = page.and_then(|page| match looks.has(page, true, &mut vec![]) {
                Has::Not(why) => Some(why),
                _ => None,
            });
            Some((place, lacks))
        });
        let chosen = chosen.take(FROM).collect();
        (all, chosen)
    }
}

impl Bridge {
    /// What the spotlight shows. Titles that need it are asked about; Board is new once they have
    /// answered. Without `patient` it's made of what's there.
    pub fn highlights(&self, patient: bool) -> Highlights {
        let mut ask = vec![];
        let now = {
            let looks = self.looks.lock().expect("looks");
            self.read(|model| model.highlights(&looks, patient, &mut ask))
        };
        if !ask.is_empty() {
            self.look_at(ask);
        }
        now
    }

    fn look_at(&self, titles: Vec<Title>) {
        {
            let mut looks = self.looks.lock().expect("looks");
            looks
                .0
                .extend(titles.iter().map(|title| (key(title), Look::Asked)));
        }
        tracing::debug!("asking for the large pictures of {} titles", titles.len());
        let all = titles.into_iter().map(|title| {
            let (about, looks) = (self.with_picture(&title), self.looks.clone());
            async move {
                let about = tokio::time::timeout(PATIENCE, about).await;
                let look = match about.ok().flatten() {
                    Some(about) => Look::Found(Box::new(about)),
                    None => Look::None(Instant::now()),
                };
                // Unless somebody else is here by now, with addons of their own.
                let mut looks = looks.lock().expect("looks");
                if let Some(asked) = looks.0.get_mut(&key(&title)) {
                    *asked = look;
                }
            }
        });
        let all = join_all(all);
        self.tokio().spawn(async move {
            all.await;
            let board = Change::State(vec![Field::Board]);
            let _ = DesktopEnv::shared().changes.unbounded_send(board);
        });
    }

    /// What the first addon that has a large picture of it says of a title.
    fn with_picture(
        &self,
        title: &Title,
    ) -> impl Future<Output = Option<MetaItemPreview>> + Send + use<> {
        let path = ResourcePath::without_extra(META_RESOURCE_NAME, &title.kind, title.key());
        let addons = self.read(|model| model.who_knows(&path));
        async move {
            for addon in addons {
                let answer = DesktopEnv::addon_transport(&addon).resource(&path);
                if let Ok(ResourceResponse::Meta { meta }) = answer.await
                    && meta.preview.background.is_some()
                {
                    return Some(meta.preview);
                }
            }
            None
        }
    }

    /// Board's catalogs, and which of them were chosen for the spotlight, with what those lack.
    pub fn spotlight_sources(&self) -> (Vec<Source>, Vec<(usize, Option<Lacks>)>) {
        let looks = self.looks.lock().expect("looks");
        self.read(|model| model.spotlight_sources(&looks))
    }

    pub fn show_spotlight(&self, show: bool) {
        self.change_settings(|settings| settings.board_spotlight.enabled = show);
    }

    pub fn repeat_spotlight(&self, repeat: bool) {
        self.change_settings(|settings| settings.board_spotlight.show_catalog_rows = repeat);
    }

    pub fn take_spotlight_from(&self, sources: &[&Source]) {
        let catalogs = sources.iter().map(|source| source.request.clone());
        let catalogs = catalogs.collect();
        self.change_settings(|settings| settings.board_spotlight.catalogs = catalogs);
    }
}
