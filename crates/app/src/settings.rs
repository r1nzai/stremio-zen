//! Settings: how things play, sound and look. What belongs to an account is on its own page.

use std::path::{Path, PathBuf};

use bridge::{Autoplay, Bridge, Ours, Playback, Shape, Tastes};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FontWeight, IntoElement, ScrollHandle,
    SharedString, Window, black, div, hsla, prelude::*, px, rgba, size,
};
use zen::{
    ActiveTheme, Button, ButtonVariant, RadioCard, RadioCards, Segmented, SegmentedItem, Select,
    SelectItem, TextSize, Theme, ThemePreset, ThemeSettings, Toast, Tone, Topography, ZenTextExt,
    set_theme,
};

use url::Url;

use crate::{
    art::Look,
    card::{self, look},
    keys,
    look::{round, round_card},
    place::{Block, GAP, HasSheet, Sheet, columns, part, sheet, titled},
    profiles::ProfilesPage,
    remembered::{Habits, change_habits, habits},
    shared::{Page, Section, Shared, Wants},
    sources::SourcesPage,
    tastes::{self, HasTastes, Setting, toggle},
    update::COMMIT,
    waits,
    watch::OWN_OPTIONS,
    zoom,
};

const POSTERS: [(u32, &str); 4] = [
    (80, "Small"),
    (100, "Normal"),
    (120, "Large"),
    (135, "Extra large"),
];

pub struct Settings {
    section: Section,
    scroll: ScrollHandle,
    folder: PathBuf,
    /// As core and our own file have them.
    tastes: Tastes,
    autoplay: Autoplay,
    playback: Playback,
    ours: Ours,
    habits: Habits,
    hides_unseen: bool,
}

impl Settings {
    pub fn habits(&self) -> &Habits {
        &self.habits
    }

    pub fn new(bridge: &Bridge, folder: &Path) -> Self {
        Self {
            section: Section::default(),
            scroll: ScrollHandle::new(),
            folder: folder.to_owned(),
            tastes: bridge.read(|model| model.tastes()),
            autoplay: bridge.read(|model| model.autoplay()),
            playback: bridge.read(|model| model.playback()),
            ours: bridge.ours(),
            habits: habits(bridge),
            hides_unseen: bridge.read(|model| model.hides_unseen()),
        }
    }
}

/// The posters' size, the colour and the lines behind the pages, as they were chosen.
pub fn wear(habits: &Habits, cx: &mut App) {
    card::set_scale(habits.posters.unwrap_or(100));
    let preset = habits.colour.as_deref().and_then(ThemePreset::from_id);
    let settings = ThemeSettings::from(preset.unwrap_or_default()).topography(lines(habits));
    set_theme(cx, Theme::from_settings(settings, true));
}

/// None unless they were asked for: words stand on every page, and lines run through them.
fn lines(habits: &Habits) -> Topography {
    let lines = habits.lines.as_deref().and_then(Topography::from_id);
    lines.unwrap_or(Topography::Off)
}

impl HasTastes for SettingsPage {
    fn tastes(&self) -> &Tastes {
        &self.settings.tastes
    }

    fn taste(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Tastes)) {
        change(&mut self.settings.tastes);
        self.shared.bridge.set_tastes(self.settings.tastes.clone());
        self.tell_the_player(cx);
    }
}

/// What its samples and its words are made with.
#[derive(Default)]
pub struct OfBoard {
    /// Some titles', of the first row that has as many.
    pub posters: Vec<Option<Url>>,
    /// No addon had anything for the spotlight.
    pub no_pictures: bool,
}

/// The page of them, whichever section shows.
pub struct SettingsPage {
    pub shared: Shared,
    pub sources: Entity<SourcesPage>,
    pub profiles: Entity<ProfilesPage>,
    pub of_board: OfBoard,
    pub settings: Settings,
}

impl EventEmitter<Wants> for SettingsPage {}

impl SettingsPage {
    pub fn new(shared: &Shared, cx: &mut Context<Self>) -> Self {
        Self {
            shared: shared.clone(),
            settings: Settings::new(&shared.bridge, shared.now.folder()),
            sources: cx.new(|_| SourcesPage::new(shared)),
            profiles: cx.new(|cx| ProfilesPage::new(shared, cx)),
            of_board: OfBoard::default(),
        }
    }

    /// Reads them again: the player's panel changes some too.
    pub fn read(&mut self) {
        let Settings {
            section,
            scroll,
            folder,
            ..
        } = &self.settings;
        self.settings = Settings {
            section: *section,
            scroll: scroll.clone(),
            ..Settings::new(&self.shared.bridge, folder)
        };
    }

    /// What plays in its corner follows at once.
    fn tell_the_player(&mut self, cx: &mut Context<Self>) {
        if let Some(watch) = self.shared.now.watch() {
            watch.update(cx, |watch, cx| watch.read(cx));
        }
        cx.notify();
    }

    fn set_playback(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Playback)) {
        change(&mut self.settings.playback);
        self.shared.bridge.set_playback(self.settings.playback);
        self.tell_the_player(cx);
    }

    fn set_looks(&mut self, cx: &mut Context<Self>, set: impl Fn(&mut Habits)) {
        set(&mut self.settings.habits);
        change_habits(&self.shared.bridge, set);
        wear(&self.settings.habits, cx);
        cx.notify();
    }

    /// Another of its sections, from its top.
    pub fn show(&mut self, section: Section, window: &Window, cx: &mut Context<Self>) {
        self.settings.section = section;
        let profiles = section == Section::Profiles;
        self.profiles.update(cx, |page, _| page.open(profiles));
        if section == Section::Sources {
            self.sources.update(cx, |page, cx| page.read(window, cx));
        }
        self.scroll(cx).set_offset(gpui::Point::default());
        cx.notify();
    }

    pub fn section(&self) -> Section {
        self.settings.section
    }

    /// The page is left.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.profiles.update(cx, |page, _| page.open(false));
    }

    fn scroll(&self, cx: &App) -> ScrollHandle {
        match self.settings.section {
            Section::Sources => self.sources.read(cx).scroll.clone(),
            Section::Profiles => self.profiles.read(cx).scroll.clone(),
            Section::Trakt => self.shared.trakt.read(cx).scroll.clone(),
            _ => self.settings.scroll.clone(),
        }
    }

    fn playback_settings(&self, cx: &mut Context<Self>) -> Vec<Block> {
        let Settings {
            autoplay,
            playback,
            ours,
            ..
        } = &self.settings;
        let next = vec![
            Setting::new(
                "Play the next episode",
                toggle("autoplay", "Play the next episode", autoplay.on, cx, {
                    |this, on, cx| {
                        this.settings.autoplay.on = on;
                        this.shared.bridge.set_autoplay(on);
                        this.tell_the_player(cx);
                    }
                }),
            )
            .says("Starts by itself when an episode ends. You can still stop it."),
            Setting::new(
                "Offer it before the end",
                seconds(
                    "notice",
                    &[10, 15, 20, 25, 30, 35, 45, 60, 90],
                    playback.notice,
                    |seconds| format!("{seconds} seconds"),
                    |playback, to| playback.notice = to,
                    cx,
                ),
            )
            .says("Used when Stremio doesn't know where the credits begin."),
            Setting::new(
                "Skip intros and recaps",
                toggle("skips", "Skip intros and recaps", ours.skips, cx, {
                    |this, on, cx| {
                        this.settings.ours.skips = on;
                        this.shared.bridge.change_ours(|ours| ours.skips = on);
                        this.tell_the_player(cx);
                    }
                }),
            )
            .says("By itself, without a button to press. Needs Stremio premium."),
            Setting::new(
                "Blur what you haven't seen",
                toggle(
                    "hide-unseen",
                    "Blur what you haven't seen",
                    self.settings.hides_unseen,
                    cx,
                    |this, on, cx| {
                        this.settings.hides_unseen = on;
                        this.shared.bridge.set_hides_unseen(on);
                        this.tell_the_player(cx);
                    },
                ),
            )
            .says("The pictures of episodes, until you've watched them."),
        ];
        let steps = [3, 5, 10, 15, 20, 30, 60];
        let keys = vec![
            Setting::new(
                "Left and right arrow",
                seconds(
                    "step",
                    &steps,
                    playback.step,
                    |seconds| format!("{seconds} seconds"),
                    |playback, to| playback.step = to,
                    cx,
                ),
            ),
            Setting::new(
                "With Shift held",
                seconds(
                    "short-step",
                    &[1, 2, 3, 5, 10],
                    playback.short_step,
                    |seconds| match seconds {
                        1 => "1 second".into(),
                        _ => format!("{seconds} seconds"),
                    },
                    |playback, to| playback.short_step = to,
                    cx,
                ),
            ),
        ];
        let video = vec![
            Setting::new(
                "Pause when minimized",
                toggle(
                    "pause-minimized",
                    "Pause when minimized",
                    playback.pause_minimized,
                    cx,
                    |this, on, cx| this.set_playback(cx, |playback| playback.pause_minimized = on),
                ),
            )
            .says("Plays on when you open the window again."),
            Setting::new(
                "Use the graphics card",
                toggle(
                    "hardware",
                    "Use the graphics card",
                    playback.hardware,
                    cx,
                    |this, on, cx| this.set_playback(cx, |playback| playback.hardware = on),
                ),
            )
            .says("Turn it off if the picture has wrong colours or blocks in it."),
            Setting::new(
                "Upscale with NVIDIA RTX",
                toggle(
                    "upscale",
                    "Upscale with NVIDIA RTX",
                    playback.upscales,
                    cx,
                    |this, on, cx| this.set_playback(cx, |playback| playback.upscales = on),
                ),
            )
            .says("Makes a small picture sharper on a large screen. Only with such a card."),
            Setting::new(
                "mpv's own options",
                Button::new("mpv-options")
                    .variant(ButtonVariant::Outline)
                    .child("Open mpv.conf")
                    .on_click(cx.listener(|this, _, window, cx| this.open_mpv_options(window, cx))),
            )
            .says("For what isn't a setting here. Counts from the next film on."),
        ];
        let screen = vec![
            Setting::new(
                "Clock",
                toggle("clock", "Clock", playback.clock, cx, |this, on, cx| {
                    this.set_playback(cx, |playback| playback.clock = on);
                }),
            )
            .says("The time, and when the film ends, with the controls."),
            Setting::new(
                "Loading speed",
                toggle(
                    "tells-loading",
                    "Loading speed",
                    playback.tells_loading,
                    cx,
                    |this, on, cx| this.set_playback(cx, |playback| playback.tells_loading = on),
                ),
            )
            .says("Under the spinner, while you wait."),
        ];
        let mut sound = tastes::languages(self, false, cx);
        sound.push(
            Setting::new(
                "Send Dolby and DTS untouched",
                toggle(
                    "passthrough",
                    "Send Dolby and DTS untouched",
                    playback.passthrough,
                    cx,
                    |this, on, cx| this.set_playback(cx, |playback| playback.passthrough = on),
                ),
            )
            .says("For a receiver or soundbar that decodes them. You set the volume there then."),
        );
        vec![
            part("Episodes", next, cx),
            part("Audio language", sound, cx),
            part("Video", video, cx),
            part("On the screen", screen, cx),
            part("Skip back and forward", keys, cx),
        ]
    }

    /// The file that mpv reads by itself, made if it isn't there, in an editor.
    fn open_mpv_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let file = self.settings.folder.join(OWN_OPTIONS);
        let there = file.exists()
            || std::fs::write(
                &file,
                "# One of mpv's options in a line, such as deband=yes\n",
            )
            .is_ok();
        if there {
            // Windows has nothing by itself for a file called like that.
            if cfg!(windows) {
                let _ = std::process::Command::new("notepad").arg(&file).spawn();
            } else {
                cx.open_with_system(&file);
            }
        } else {
            Toast::new("The file can't be made")
                .description(file.display().to_string())
                .tone(Tone::Negative)
                .show(window, cx);
        }
    }

    fn subtitle_settings(&self, cx: &mut Context<Self>) -> Vec<Block> {
        let languages = tastes::languages(self, true, cx);
        let look = tastes::look(self, cx);
        // As wide as the column, in a picture's shape.
        let sample = titled("Preview").child(self.sample(cx));
        let look = part("Style", look, cx);
        let languages = part("Language", languages, cx);
        vec![Block::new(380.0, sample), look, languages]
    }

    /// A line of subtitles over something bright and something dark, as they'd look.
    fn sample(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tastes = &self.settings.tastes;
        let height = 300.0;
        let behind = colour(&tastes.behind);
        let shade = |x: f32, y: f32| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .text_color(colour(&tastes.outline))
        };
        // mpv's own size is this share of the picture's height.
        let size = height * 0.076 * f32::from(tastes.size) / 100.0;
        let words = "This is how subtitles will look.";
        let line = div()
            .relative()
            .px(px(6.0))
            .bg(behind)
            .text_size(px(size))
            .line_height(px(size * 1.3))
            .when(tastes.bold, |line| line.font_weight(FontWeight::BOLD))
            .when(behind.a == 0.0, |line| {
                let edge = (size * 0.06).max(1.0);
                let around = [(-edge, 0.0), (edge, 0.0), (0.0, -edge), (0.0, edge)];
                line.children(around.map(|(x, y)| shade(6.0 + x, y).child(words)))
            })
            .child(
                div()
                    .relative()
                    .text_color(colour(&tastes.text))
                    .child(words),
            );
        div()
            .relative()
            .h(px(height))
            .overflow_hidden()
            .rounded(round_card(cx))
            .bg(gpui::linear_gradient(
                100.0,
                gpui::linear_color_stop(hsla(0.62, 0.35, 0.16, 1.0), 0.0),
                gpui::linear_color_stop(hsla(0.09, 0.55, 0.78, 1.0), 1.0),
            ))
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(height * f32::from(tastes.up).min(85.0) / 100.0))
                    .flex()
                    .justify_center()
                    .whitespace_nowrap()
                    .child(line),
            )
    }

    fn look_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Block> {
        let habits = &self.settings.habits;
        let this = cx.weak_entity();
        let now = habits.colour.as_deref().and_then(ThemePreset::from_id);
        let colours = ThemePreset::ALL.iter().map(|preset| {
            let own = Theme::from_settings((*preset).into(), true).tokens;
            RadioCard::new(preset.id())
                .child(
                    div()
                        .flex_none()
                        .size(px(20.0))
                        .rounded_full()
                        .bg(own.primary.color(1.0)),
                )
                .child(preset.label())
        });
        let colours = RadioCards::new("colour", colours)
            .value(Some(now.unwrap_or_default().id()))
            .on_change(move |to: &SharedString, _, cx| {
                let to = to.to_string();
                let _ = this.update(cx, |this, cx| {
                    this.set_looks(cx, |habits| habits.colour = Some(to.clone()));
                });
            })
            .grid()
            .grid_cols(3)
            .gap(px(12.0));
        let this = cx.weak_entity();
        let sizes = Segmented::new(
            "posters",
            POSTERS.map(|(percent, name)| SegmentedItem::new(percent.to_string()).child(name)),
        )
        .aria_label("Posters")
        .fill(true)
        .value(Some(habits.posters.unwrap_or(100).to_string()))
        .on_change(move |to, _, cx| {
            let to = to.parse().ok();
            let _ = this.update(cx, |this, cx| {
                this.set_looks(cx, |habits| habits.posters = to)
            });
        });
        let this = cx.weak_entity();
        let lines = Segmented::new(
            "lines",
            [
                (Topography::Off, "Off"),
                (Topography::Subtle, "Faint"),
                (Topography::Visible, "Clear"),
            ]
            .map(|(lines, name)| SegmentedItem::new(lines.id()).child(name)),
        )
        .aria_label("Lines behind the pages")
        .value(Some(lines(habits).id()))
        .on_change(move |to, _, cx| {
            let to = to.to_string();
            let _ = this.update(cx, |this, cx| {
                this.set_looks(cx, |habits| habits.lines = Some(to.clone()))
            });
        });
        let this = cx.weak_entity();
        let large = Segmented::new(
            "zoom",
            zoom::STEPS.map(|percent| {
                SegmentedItem::new(percent.to_string()).child(format!("{percent}%"))
            }),
        )
        .aria_label("Size of everything")
        .fill(true)
        .value(Some(format!(
            "{:.0}",
            zoom::of(&self.shared.bridge) * 100.0
        )))
        .on_change(move |to: &SharedString, _, cx| {
            let Ok(to) = to.parse() else { return };
            let _ = this.update(cx, |_, cx| cx.emit(Wants::Zoom(to)));
        });
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let large = titled("Size of everything")
            .child(div().pt(px(8.0)).child(large))
            .child(
                div()
                    .pt(px(12.0))
                    .text(TextSize::Sm)
                    .text_color(muted)
                    .child("Ctrl with + and - does the same, and with 0 it's back at 100%."),
            );
        let samples = self.some_posters(window, cx);
        let tall = card::height() + 160.0;
        let posters = titled("Posters")
            .child(div().pt(px(8.0)).child(sizes))
            .child(samples);
        vec![
            Block::new(
                240.0,
                titled("Colour").child(div().pt(px(8.0)).child(colours)),
            ),
            Block::new(tall, posters),
            Block::new(150.0, large),
            part(
                "Background",
                vec![Setting::new("Lines behind the pages", lines).says("Contours, as on a map.")],
                cx,
            ),
        ]
    }

    /// Some of Board's, as large as they are there.
    fn some_posters(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let area = size(px(card::width(Shape::Poster)), px(card::height()));
        let links = &self.of_board.posters;
        let all = (0..6).map(|at| {
            let link = links.get(at).cloned().flatten();
            let look = link.map(|link| look(&self.shared.art, &link, area, window, cx));
            div()
                .relative()
                .flex_none()
                .w(area.width)
                .h(area.height)
                .child(waits::picture(
                    ("sample", at),
                    look.unwrap_or(Look::Missing),
                    area,
                    round(cx),
                    cx,
                ))
        });
        let all: Vec<_> = all.collect();
        div()
            .mt(px(GAP))
            .h(area.height)
            .overflow_hidden()
            .flex()
            // As many as are whole: the others are on lines below, out of view.
            .flex_wrap()
            .gap(px(16.0))
            .children(all)
    }

    fn about(&self, cx: &mut Context<Self>) -> Vec<Block> {
        let folder = self.settings.folder.clone();
        let log = folder.join("log.txt");
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let shows = |id: &'static str, path: PathBuf| {
            Button::new(id)
                .variant(ButtonVariant::Outline)
                .child("Show in folder")
                .on_click(move |_, _, cx| cx.reveal_path(&path))
        };
        let short = COMMIT.get(..8).unwrap_or(COMMIT);
        let updates = Button::new("updates")
            .variant(ButtonVariant::Outline)
            .child("Updates")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Wants::Go(Page::Updates))));
        let mut version = Setting::new(
            concat!("Version ", env!("CARGO_PKG_VERSION")),
            updates.into_any_element(),
        );
        if !short.is_empty() {
            version = version.says(format!("Built from {short}"));
        }
        let files = vec![
            Setting::new("Log", shows("log", log))
                .says("Send it when something goes wrong. It has no links or passwords in it."),
            Setting::new("Data", shows("data", folder))
                .says("Your settings, and pictures and answers kept so that pages open at once."),
        ];
        let licences = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.join("licences.txt")))
            .filter(|file| file.is_file());
        let made = "Stremio Zen is a personal client for Stremio. It isn't made or endorsed by \
                    Stremio. It stands on stremio-core, mpv, GPUI and Zen.";
        let made = titled("What it's made of")
            .child(div().text(TextSize::Sm).text_color(muted).child(made))
            .children(licences.map(|file| {
                div()
                    .pt(px(16.0))
                    .flex()
                    .child(shows("licences", file).child("Licences"))
            }));
        vec![
            part("Stremio Zen", vec![version], cx),
            part("Files on this PC", files, cx),
            Block::new(150.0, made),
        ]
    }
}

impl HasSheet for SettingsPage {
    fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Sheet {
        let blocks = match self.settings.section {
            Section::Sources => return sheet(&self.sources, window, cx),
            Section::Trakt => return sheet(&self.shared.trakt, window, cx),
            Section::Profiles => return sheet(&self.profiles, window, cx),
            Section::Playback => self.playback_settings(cx),
            Section::Subtitles => self.subtitle_settings(cx),
            Section::Look => self.look_settings(window, cx),
            Section::Rows => self.arrange_settings(window, cx),
            Section::Keys => keys_there_are(),
            Section::ThisPc => self.this_pc_settings(cx),
            Section::About => self.about(cx),
        };
        Sheet::new(columns(blocks, window), &self.settings.scroll)
    }
}

fn keys_there_are() -> Vec<Block> {
    let lists = keys::APP.iter().chain(keys::PLAYER);
    lists
        .map(|(name, keys)| {
            let list = titled(*name).children(keys.iter().map(keys::line));
            Block::new(72.0 + 36.0 * keys.len() as f32, list)
        })
        .collect()
}

/// `#RRGGBBAA`.
fn colour(text: &str) -> gpui::Hsla {
    let digits = text.trim_start_matches('#');
    let whole = u32::from_str_radix(digits, 16).ok();
    match (digits.len(), whole) {
        (8, Some(colour)) => rgba(colour).into(),
        (6, Some(colour)) => rgba(colour << 8 | 0xff).into(),
        _ => black(),
    }
}

/// One of some lengths of time, with the one there is even if it's from another app.
fn seconds(
    id: &'static str,
    all: &[u32],
    now: u32,
    says: fn(u32) -> String,
    set: fn(&mut Playback, u32),
    cx: &mut Context<SettingsPage>,
) -> impl IntoElement + use<> {
    let mut all = all.to_vec();
    if !all.contains(&now) {
        all.push(now);
        all.sort_unstable();
    }
    let this = cx.weak_entity();
    Select::new(id)
        .value(Some(now.to_string()))
        .items(
            all.into_iter()
                .map(|seconds| SelectItem::new(seconds.to_string(), says(seconds))),
        )
        .on_change(move |to: &SharedString, _, cx| {
            let Ok(to) = to.parse() else { return };
            let _ = this.update(cx, |this, cx| {
                this.set_playback(cx, |playback| set(playback, to));
            });
        })
        .w(px(190.0))
}

#[cfg(test)]
mod tests {
    use gpui::white;

    use super::*;

    #[test]
    fn reads_stremios_colours() {
        assert_eq!(colour("#FFFFFFFF"), white());
        assert_eq!(colour("#00000000").a, 0.0);
        // The outline comes without how much it shows.
        assert_eq!(colour("#000000"), black());
        assert_eq!(colour("red"), black());
    }
}
