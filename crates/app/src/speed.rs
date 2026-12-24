//! What the app costs and how long things take, measured as it runs (specs/00-bar.md).

use std::time::{Duration, Instant};

use bridge::RowState;
use gpui::{AnyElement, ClipboardItem, Context, IntoElement, Task, Window, div, prelude::*, px};
use zen::{ActiveTheme, Button, ButtonVariant, Card, ScrollArea, TextSize, Toast, ZenTextExt};

use crate::{
    board::{Board, head},
    frame::{MARGIN, TOP},
    measure::{megabytes, memory},
    root::Root,
};

const EACH: Duration = Duration::from_secs(1);

pub struct Speed {
    started: Instant,
    first_frame: Option<Duration>,
    first_row: Option<Duration>,
    /// The three rows a first screen has.
    first_screen: Option<Duration>,
    now: u64,
    most: u64,
    looked: Option<Instant>,
    last_search: Option<Duration>,
    first_picture: Option<u64>,
    /// Draws the page again in a second.
    tick: Option<Task<()>>,
}

impl Speed {
    pub fn new(started: Instant) -> Self {
        Self {
            started,
            first_frame: None,
            first_row: None,
            first_screen: None,
            now: 0,
            most: 0,
            looked: None,
            last_search: None,
            first_picture: None,
            tick: None,
        }
    }

    /// A frame is being drawn with `board` as it is.
    pub fn drawn(&mut self, board: &Board) {
        let now = self.started.elapsed();
        if self.first_frame.is_none() {
            self.first_frame = Some(now);
            tracing::info!("first frame after {now:?}");
        }
        if self.first_screen.is_none() {
            let ready = |row: &&bridge::Row| matches!(&row.state, RowState::Ready(titles) if !titles.is_empty());
            let rows = board.rows.iter().filter(ready).count();
            if rows > 0 && self.first_row.is_none() {
                self.first_row = Some(now);
                tracing::info!("first row after {now:?}");
            }
            if rows >= 3 {
                self.first_screen = Some(now);
                tracing::info!("first screen after {now:?}");
            }
        }
        if self.looked.is_none_or(|at| at.elapsed() > EACH) {
            self.looked = Some(Instant::now());
            self.now = memory().unwrap_or(0);
            self.most = self.most.max(self.now);
        }
    }

    pub fn searched(&mut self, took: Duration) {
        tracing::info!("AIOStreams answered after {took:?}");
        self.last_search = Some(took);
    }

    pub fn played(&mut self, first_picture: Option<u64>) {
        if let Some(ms) = first_picture {
            tracing::info!("first picture after {ms} ms");
            self.first_picture = Some(ms);
        }
    }
}

fn time(took: Option<Duration>) -> String {
    took.map_or_else(|| "not yet".into(), |took| milliseconds(took.as_millis()))
}

fn milliseconds(ms: u128) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        format!("{:.1} s", ms as f64 / 1000.0)
    }
}

impl Root {
    fn figures(&self, cx: &gpui::App) -> Vec<(&'static str, String)> {
        let speed = &self.speed;
        vec![
            ("Memory now", megabytes(speed.now)),
            ("Most memory so far", megabytes(speed.most)),
            (
                "Pictures in memory",
                megabytes(self.art.read(cx).held() as u64),
            ),
            ("First frame after start", time(speed.first_frame)),
            ("First row of posters", time(speed.first_row)),
            ("First three rows", time(speed.first_screen)),
            ("Last AIOStreams search", time(speed.last_search)),
            (
                "Last time to picture",
                speed
                    .first_picture
                    .map_or_else(|| "not yet".into(), |ms| milliseconds(ms.into())),
            ),
        ]
    }

    /// The page as text, to paste somewhere. Hosts of addons are in it, links aren't.
    fn report(&self, cx: &gpui::App) -> String {
        let mut text = format!("Stremio Zen {}\n", env!("CARGO_PKG_VERSION"));
        for (name, value) in self.figures(cx) {
            text += &format!("{name}: {value}\n");
        }
        for timing in self.bridge.timings() {
            text += &format!(
                "{}: median {}, slowest {}, {} requests, {} failed, {} from disk\n",
                timing.host,
                milliseconds(timing.median.as_millis()),
                milliseconds(timing.slowest.as_millis()),
                timing.requests,
                timing.failed,
                timing.from_disk,
            );
        }
        text
    }

    pub fn speed_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // The figures move, so the page keeps up.
        self.speed.tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(EACH).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
        let muted = cx.theme().tokens.muted_foreground.color(1.0);
        let figures = self.figures(cx).into_iter().map(|(name, value)| {
            Card::new()
                .p(px(16.0))
                .w(px(210.0))
                .child(div().text(TextSize::Xs).text_color(muted).child(name))
                .child(
                    div()
                        .pt(px(4.0))
                        .text(TextSize::Xl)
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(value),
                )
        });
        let addons = self.bridge.timings().into_iter().map(|timing| {
            let cell = |text: String, width: f32| {
                div()
                    .w(px(width))
                    .flex_none()
                    .text_right()
                    .text_color(muted)
                    .child(text)
            };
            div()
                .h(px(40.0))
                .flex()
                .items_center()
                .gap(px(16.0))
                .child(div().flex_1().min_w_0().truncate().child(timing.host))
                .child(cell(milliseconds(timing.median.as_millis()), 80.0))
                .child(cell(
                    format!("{} at worst", milliseconds(timing.slowest.as_millis())),
                    130.0,
                ))
                .child(cell(format!("{} asked", timing.requests), 80.0))
                .child(cell(format!("{} from disk", timing.from_disk), 100.0))
                .child(cell(format!("{} failed", timing.failed), 80.0))
        });
        ScrollArea::new("speed")
            .size_full()
            .child(
                div()
                    .pt(px(TOP + 24.0))
                    .pb(self.foot(window, cx))
                    .child(head("This app", "measured as it runs", cx))
                    .child(
                        div()
                            .px(px(MARGIN))
                            .pb(px(28.0))
                            .flex()
                            .flex_wrap()
                            .gap(px(12.0))
                            .children(figures),
                    )
                    .child(head(
                        "Addons",
                        "how long each takes to answer, slowest first",
                        cx,
                    ))
                    .child(
                        div()
                            .px(px(MARGIN))
                            .child(Card::new().px(px(20.0)).py(px(8.0)).children(addons)),
                    )
                    .child(
                        div().p(px(MARGIN)).flex().child(
                            Button::new("copy")
                                .variant(ButtonVariant::Outline)
                                .child("Copy these figures")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let report = this.report(cx);
                                    cx.write_to_clipboard(ClipboardItem::new_string(report));
                                    Toast::new("Copied").show(window, cx);
                                })),
                        ),
                    ),
            )
            .into_any_element()
    }
}
