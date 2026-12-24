//! Settings: how things play, sound and look. What belongs to an account is on its own page.

use std::path::{Path, PathBuf};

use bridge::{Autoplay, Bridge, Ours, Playback, Tastes};
use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ScrollHandle, SharedString, Window, black,
    div, hsla, prelude::*, px, rgba,
};
use zen::{
    ActiveTheme, Button, ButtonVariant, Card, Pill, Pills, ScrollArea, Segmented, SegmentedItem,
    Select, SelectItem, SideNav, SideNavLink, TextSize, Theme, ThemePreset, Toggle, ZenTextExt,
    set_theme,
};

use crate::{
    board::head,
    card,
    frame::{MARGIN, TOP},
    keys,
    look::round_card,
    remembered::{Looks, change, looks},
    root::{Page, Root},
    tastes::{self, HasTastes, Setting},
    update::COMMIT,
};

/// With this much width the sections stand beside what's in them; with less, over it.
const BESIDE: f32 = 900.0;
const POSTERS: [(u32, &str); 4] = [
    (80, "Small"),
    (100, "Usual"),
    (120, "Large"),
    (135, "Larger"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Playback,
    Sound,
    Subtitles,
    Look,
    Sources,
    Trakt,
    Keys,
    About,
}

impl Section {
    const ALL: [Self; 8] = [
        Self::Playback,
        Self::Sound,
        Self::Subtitles,
        Self::Look,
        Self::Sources,
        Self::Trakt,
        Self::Keys,
        Self::About,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Playback => "Playback",
            Self::Sound => "Sound",
            Self::Subtitles => "Subtitles",
            Self::Look => "Look",
            Self::Sources => "AIOStreams",
            Self::Trakt => "Trakt",
            Self::Keys => "Keys",
            Self::About => "About",
        }
    }
}

pub struct Settings {
    section: Section,
    scroll: ScrollHandle,
    folder: PathBuf,
    /// As core and our own file have them.
    tastes: Tastes,
    autoplay: Autoplay,
    playback: Playback,
    ours: Ours,
    looks: Looks,
}

impl Settings {
    pub fn new(bridge: &Bridge, folder: &Path) -> Self {
        Self {
            section: Section::default(),
            scroll: ScrollHandle::new(),
            folder: folder.to_owned(),
            tastes: bridge.read(|model| model.tastes()),
            autoplay: bridge.read(|model| model.autoplay()),
            playback: bridge.read(|model| model.playback()),
            ours: bridge.ours(),
            looks: looks(bridge),
        }
    }
}

/// The posters' size and the colour, as they were chosen.
pub fn wear(looks: &Looks, cx: &mut App) {
    card::set_scale(looks.posters.unwrap_or(100));
    let preset = looks.colour.as_deref().and_then(ThemePreset::from_id);
    set_theme(
        cx,
        Theme::from_settings(preset.unwrap_or_default().into(), true),
    );
}

impl HasTastes for Root {
    fn tastes(&self) -> &Tastes {
        &self.settings.tastes
    }

    fn taste(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Tastes)) {
        change(&mut self.settings.tastes);
        self.bridge.set_tastes(self.settings.tastes.clone());
        self.tell_the_player(cx);
    }
}

impl Root {
    /// Reads them again: the player's panel changes some too.
    pub fn read_settings(&mut self) {
        let Settings {
            section,
            scroll,
            folder,
            ..
        } = &self.settings;
        self.settings = Settings {
            section: *section,
            scroll: scroll.clone(),
            ..Settings::new(&self.bridge, folder)
        };
    }

    /// What plays in its corner follows at once.
    fn tell_the_player(&mut self, cx: &mut Context<Self>) {
        if let Some(watch) = &self.watch {
            watch.update(cx, |watch, cx| watch.read(cx));
        }
        cx.notify();
    }

    fn set_playback(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Playback)) {
        change(&mut self.settings.playback);
        self.bridge.set_playback(self.settings.playback);
        self.tell_the_player(cx);
    }

    fn set_looks(&mut self, cx: &mut Context<Self>, set: impl Fn(&mut Looks)) {
        set(&mut self.settings.looks);
        change(&self.bridge, set);
        wear(&self.settings.looks, cx);
        cx.notify();
    }

    pub fn open_settings(
        &mut self,
        section: Option<Section>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(section) = section {
            self.show_section(section, window, cx);
        }
        self.go(Page::Settings, window, cx);
    }

    fn show_section(&mut self, section: Section, window: &Window, cx: &mut Context<Self>) {
        self.settings.section = section;
        if section == Section::Sources {
            self.read_sources(window, cx);
        }
        self.settings.scroll.set_offset(gpui::Point::default());
        cx.notify();
    }

    pub fn settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let beside = window.viewport_size().width >= px(BESIDE);
        let now = self.settings.section;
        let inside = match now {
            Section::Playback => self.playback_settings(cx),
            Section::Sound => self.sound_settings(cx),
            Section::Subtitles => self.subtitle_settings(cx),
            Section::Look => self.look_settings(cx),
            Section::Sources => self.source_settings(cx),
            Section::Trakt => self.trakt_settings(cx),
            Section::Keys => keys_there_are(cx),
            Section::About => self.about(cx),
        };
        let places = if beside {
            let links = Section::ALL.map(|section| {
                SideNavLink::new(section.name())
                    .active(section == now)
                    .child(section.name())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_section(section, window, cx);
                    }))
            });
            div().flex_none().w(px(200.0)).child(
                SideNav::new("sections")
                    .aria_label("Settings")
                    .children(links),
            )
        } else {
            let pills = Section::ALL.map(|section| {
                Pill::new(section.name())
                    .active(section == now)
                    .child(section.name())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.show_section(section, window, cx);
                    }))
            });
            div().flex_none().child(Pills::new("sections", pills))
        };
        let save = (now == Section::Sources)
            .then(|| self.sources_to_save(cx))
            .flatten();
        let side = if beside { 232.0 } else { 0.0 };
        let save = save.map(|save| {
            div()
                .flex_none()
                .pt(px(8.0))
                .pb(self.foot(window, cx) - px(12.0))
                .pl(px(MARGIN + side))
                .pr(px(MARGIN))
                .child(div().max_w(px(720.0)).child(save))
        });
        let page = ScrollArea::new("settings")
            .track_scroll(&self.settings.scroll)
            .size_full()
            .child(
                div()
                    .pt(px(TOP + 24.0))
                    .pb(self.foot(window, cx))
                    .px(px(MARGIN))
                    .flex()
                    .map(|page| if beside { page } else { page.flex_col() })
                    .gap(px(if beside { 32.0 } else { 20.0 }))
                    .child(places)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(720.0))
                            .flex()
                            .flex_col()
                            .gap(px(28.0))
                            .children(inside),
                    ),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(page))
            .children(save)
            .into_any_element()
    }

    fn playback_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
                        this.bridge.set_autoplay(on);
                        this.tell_the_player(cx);
                    }
                }),
            )
            .says("It starts by itself when one ends, with a chance to stay."),
            Setting::new(
                "Announce it",
                seconds(
                    "notice",
                    &[10, 15, 20, 25, 30, 35, 45, 60, 90],
                    playback.notice,
                    |seconds| format!("{seconds} seconds before"),
                    |playback, to| playback.notice = to,
                    cx,
                ),
            )
            .says("Before the end, where nobody knows when the credits begin."),
            Setting::new(
                "Skip intros without asking",
                toggle("skips", "Skip intros without asking", ours.skips, cx, {
                    |this, on, cx| {
                        this.settings.ours.skips = on;
                        this.bridge.change_ours(|ours| ours.skips = on);
                        this.tell_the_player(cx);
                    }
                }),
            )
            .says("Recaps too. Stremio knows them for accounts with premium."),
        ];
        let steps = [3, 5, 10, 15, 20, 30, 60];
        let keys = vec![
            Setting::new(
                "Back and on",
                seconds(
                    "step",
                    &steps,
                    playback.step,
                    |seconds| format!("{seconds} seconds"),
                    |playback, to| playback.step = to,
                    cx,
                ),
            )
            .says("With the left and right arrows."),
            Setting::new(
                "Back and on, a little",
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
            )
            .says("With Shift held."),
        ];
        let rest = vec![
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
            .says("It goes on when the window is back."),
            Setting::new(
                "Decode on the graphics card",
                toggle(
                    "hardware",
                    "Decode on the graphics card",
                    playback.hardware,
                    cx,
                    |this, on, cx| this.set_playback(cx, |playback| playback.hardware = on),
                ),
            )
            .says("Turn it off if a picture has wrong colours or blocks in it."),
        ];
        vec![
            part("Episodes", next, cx),
            part("Arrow keys", keys, cx),
            part("Player", rest, cx),
        ]
    }

    fn sound_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let languages = tastes::languages(self, false, cx);
        let through = Setting::new(
            "Dolby and DTS as they are",
            toggle(
                "passthrough",
                "Dolby and DTS as they are",
                self.settings.playback.passthrough,
                cx,
                |this, on, cx| this.set_playback(cx, |playback| playback.passthrough = on),
            ),
        )
        .says("For a receiver or a soundbar that decodes them. The volume is set there then.");
        vec![
            part("Language", languages, cx),
            part("Receiver", vec![through], cx),
        ]
    }

    fn subtitle_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let languages = tastes::languages(self, true, cx);
        let look = tastes::look(self, cx);
        vec![
            part("Language", languages, cx),
            div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(self.sample(cx))
                .child(part("How they look", look, cx))
                .into_any_element(),
        ]
    }

    /// A line of subtitles over something bright and something dark, as they'd look.
    fn sample(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tastes = &self.settings.tastes;
        let height = 180.0;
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
        let words = "This is how a line will look.";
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

    fn look_settings(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let looks = &self.settings.looks;
        let this = cx.weak_entity();
        let sizes = Segmented::new(
            "posters",
            POSTERS.map(|(percent, name)| SegmentedItem::new(percent.to_string()).child(name)),
        )
        .aria_label("Posters")
        .value(Some(looks.posters.unwrap_or(100).to_string()))
        .on_change(move |to, _, cx| {
            let to = to.parse().ok();
            let _ = this.update(cx, |this, cx| {
                this.set_looks(cx, |looks| looks.posters = to)
            });
        });
        let this = cx.weak_entity();
        let now = looks.colour.as_deref().and_then(ThemePreset::from_id);
        let colours = Select::new("colour")
            .value(Some(now.unwrap_or_default().id()))
            .items(
                ThemePreset::ALL
                    .iter()
                    .map(|preset| SelectItem::new(preset.id(), preset.label())),
            )
            .on_change(move |to: &SharedString, _, cx| {
                let to = to.to_string();
                let _ = this.update(cx, |this, cx| {
                    this.set_looks(cx, |looks| looks.colour = Some(to.clone()));
                });
            })
            .w(px(190.0));
        vec![part(
            "Look",
            vec![
                Setting::new("Posters", sizes),
                Setting::new("Colour", colours),
            ],
            cx,
        )]
    }

    fn about(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let folder = self.settings.folder.clone();
        let log = folder.join("log.txt");
        let short = COMMIT.get(..8).unwrap_or(COMMIT);
        let version = match short {
            "" => env!("CARGO_PKG_VERSION").to_owned(),
            short => format!("{} ({short})", env!("CARGO_PKG_VERSION")),
        };
        let shows = |id: &'static str, path: PathBuf| {
            Button::new(id)
                .variant(ButtonVariant::Outline)
                .child("Show")
                .on_click(move |_, _, cx| cx.reveal_path(&path))
        };
        let goes = |id: &'static str, page: Page, cx: &mut Context<Self>| {
            Button::new(id)
                .variant(ButtonVariant::Outline)
                .child("Open")
                .on_click(cx.listener(move |this, _, window, cx| this.go(page, window, cx)))
        };
        let mut rows = vec![
            Setting::new("Version", div().tabular_nums().child(version)),
            Setting::new("Updates", goes("updates", Page::Updates, cx))
                .says("What's new, and building it on this PC."),
            Setting::new("Speed", goes("speed", Page::Speed, cx))
                .says("Memory, and how long each addon takes."),
            Setting::new("Log", shows("log", log))
                .says("What to send when something goes wrong. No links or passwords are in it."),
            Setting::new("Data", shows("data", folder))
                .says("Settings, pictures and addons' answers on this PC."),
        ];
        let licences = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.join("licences.txt")))
            .filter(|file| file.is_file());
        rows.extend(licences.map(|file| Setting::new("Licences", shows("licences", file))));
        vec![part("Stremio Zen", rows, cx)]
    }
}

fn keys_there_are(cx: &mut Context<Root>) -> Vec<AnyElement> {
    let list = |name: &'static str, keys: &[(&'static str, &'static [&'static str])]| {
        div()
            .child(heading(name, cx))
            .child(
                Card::new()
                    .px(px(20.0))
                    .py(px(8.0))
                    .children(keys.iter().map(keys::line)),
            )
            .into_any_element()
    };
    vec![list("Everywhere", keys::APP), list("Player", keys::PLAYER)]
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

fn heading(name: &'static str, cx: &App) -> gpui::Div {
    head(name, "", cx).px_0()
}

/// Settings that go together, each on a line of its own.
pub fn part(name: &'static str, settings: Vec<Setting>, cx: &mut Context<Root>) -> AnyElement {
    let t = cx.theme().tokens;
    let muted = t.muted_foreground.color(1.0);
    let rows = settings.into_iter().enumerate().map(|(at, setting)| {
        div()
            .min_h(px(60.0))
            .py(px(10.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(20.0))
            .when(at > 0, |row| {
                row.border_t_1().border_color(t.tint.color(0.06))
            })
            .child(
                div().min_w_0().flex_1().child(setting.name).children(
                    setting
                        .says
                        .map(|says| div().text(TextSize::Sm).text_color(muted).child(says)),
                ),
            )
            .child(div().flex_none().child(setting.control))
    });
    div()
        .child(heading(name, cx))
        .child(Card::new().px(px(20.0)).py(px(4.0)).children(rows))
        .into_any_element()
}

pub fn toggle(
    id: &'static str,
    name: &'static str,
    on: bool,
    cx: &mut Context<Root>,
    set: fn(&mut Root, bool, &mut Context<Root>),
) -> Toggle {
    let this = cx.weak_entity();
    Toggle::new(id)
        .checked(on)
        .label(name)
        .on_change(move |on, _, cx| {
            let _ = this.update(cx, |this, cx| {
                set(this, on, cx);
                cx.notify();
            });
        })
}

/// One of some lengths of time, with the one there is even if it's from another app.
fn seconds(
    id: &'static str,
    all: &[u32],
    now: u32,
    says: fn(u32) -> String,
    set: fn(&mut Playback, u32),
    cx: &mut Context<Root>,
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
