//! What the app costs and how long things take, measured as it runs (specs/00-bar.md).

use std::time::{Duration, Instant};

use bridge::RowState;
use gpui::{
    ClipboardItem, ClipboardKind, Context, EventEmitter, FontWeight, ScrollHandle, SharedString,
    Task, Window, div, prelude::*, px,
};
use zen::{
    Button, ButtonVariant, Stat, Table, TableCell, TableContainer, TableHead, TableRow, Toast,
};

use crate::{
    board::Board,
    measure::{megabytes, memory},
    place::{HasSheet, Sheet, room},
    shared::{Shared, Wants},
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
    scroll: ScrollHandle,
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
            scroll: ScrollHandle::new(),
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

/// The page of it.
pub struct SpeedPage {
    shared: Shared,
    pub speed: Speed,
}

impl EventEmitter<Wants> for SpeedPage {}

impl SpeedPage {
    pub fn new(shared: &Shared, started: Instant) -> Self {
        Self {
            shared: shared.clone(),
            speed: Speed::new(started),
        }
    }

    fn figures(&self, cx: &gpui::App) -> Vec<(&'static str, String)> {
        let speed = &self.speed;
        vec![
            ("Memory now", megabytes(speed.now)),
            ("Most memory used", megabytes(speed.most)),
            (
                "Pictures in memory",
                megabytes(self.shared.art.read(cx).held() as u64),
            ),
            ("Window after start", time(speed.first_frame)),
            ("First posters", time(speed.first_row)),
            ("First full screen", time(speed.first_screen)),
            ("Last AIOStreams search", time(speed.last_search)),
            (
                "Last film started in",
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
        for timing in self.shared.bridge.timings() {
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
}

impl HasSheet for SpeedPage {
    fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Sheet {
        // The figures move, so the page keeps up.
        self.speed.tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(EACH).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
        let figures = self.figures(cx).into_iter();
        let figures = figures.map(|(name, value)| Stat::new(name, value));
        let across = if room(window) >= 900.0 { 4 } else { 2 };
        let figures = div()
            .grid()
            .grid_cols(across)
            .gap(px(16.0))
            .children(figures);
        // With so much the figures beside it have their room.
        let widest = room(window) * 0.4;
        let plugins = self.shared.bridge.read(|model| model.plugins());
        let rows = self.shared.bridge.timings().into_iter().map(|timing| {
            let own = plugins.iter().filter(|one| one.host() == timing.host);
            let mut names: Vec<_> = own.map(|one| one.name().to_owned()).collect();
            names.dedup();
            let name = match names.as_slice() {
                [] if timing.host == "api.strem.io" => "Your Stremio account".to_owned(),
                [] => timing.host.clone(),
                names => names.join(", "),
            };
            let figure = |says: String| TableCell::new().numeric().child(says);
            TableRow::new(SharedString::from(timing.host.clone()))
                .cell(
                    TableCell::new().child(
                        div()
                            .max_w(px(widest))
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    ),
                )
                .cell(figure(milliseconds(timing.median.as_millis())))
                .cell(figure(milliseconds(timing.slowest.as_millis())))
                .cell(figure(timing.requests.to_string()))
                .cell(figure(timing.from_disk.to_string()))
                .cell(figure(timing.failed.to_string()))
        });
        let table = Table::new("speeds")
            .header(
                TableRow::new("heads")
                    .cell(TableHead::new("Addon"))
                    .cell(TableHead::new("Usual answer").numeric())
                    .cell(TableHead::new("Slowest").numeric())
                    .cell(TableHead::new("Requests").numeric())
                    .cell(TableHead::new("From this PC").numeric())
                    .cell(TableHead::new("Failed").numeric()),
            )
            .rows(rows);
        let copy = Button::new("copy")
            .variant(ButtonVariant::Outline)
            .child("Copy all")
            .on_click(cx.listener(|this, _, window, cx| {
                let report = this.report(cx);
                cx.write_clipboard(ClipboardKind::Standard, ClipboardItem::new_string(report));
                Toast::new("Copied").show(window, cx);
            }));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(28.0))
            .child(figures)
            .child(TableContainer::new("speeds-panel", table).label("How long addons take"));
        Sheet::new(body, &self.speed.scroll).actions(copy)
    }
}
