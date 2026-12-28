//! Calendar: the episodes of the library's series on the days they come out. A month beside what
//! comes from today on, or from the day that's picked.

use bridge::{Calendar, Coming};
use chrono::{Datelike, Local, NaiveDate};
use gpui::{
    AnyElement, App, Context, Div, EventEmitter, FontWeight, IntoElement, Pixels, ScrollHandle,
    SharedString, Size, Styled, Window, div, prelude::*, px, size,
};
use zen::{
    ActiveLocale, ActiveTheme, Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconName,
    PressableExt, ScrollArea, Skeleton, TextSize, ZenTextExt,
    intl::{
        Date, DateStyle, Month, NameStyle, format_date, format_month, week_start, weekday_names,
    },
};

use crate::{
    art::Look,
    buttons::{alone, copy_link, hint, icon_button},
    card::{look, tick},
    desktop::time_of_day,
    look::{MARGIN, TOP, round, round_inside},
    menus::{title_menu, with_menu},
    shared::{Drawn, Page, Shared, Wants},
    waits,
};

/// With this much width the month stands beside the list. With less there's the list alone.
const BESIDE: f32 = 1000.0;
const LIST: f32 = 340.0;
const HEAD: f32 = 60.0;
/// In that list: how high a day's name is with what's under it, and how far one day is from the
/// next.
const DAY: f32 = 30.0;
const DAYS_APART: f32 = 20.0;
/// One with its time under its two lines.
const ROW: f32 = 78.0;
const STILL: Size<Pixels> = size(px(96.0), px(54.0));

struct Days {
    month: Month,
    day: Option<Date>,
    seen: Calendar,
    page: ScrollHandle,
    list: ScrollHandle,
}

/// Episodes of one series on one day.
struct Batch<'a>(Vec<&'a Coming>);

fn today() -> Date {
    date(Local::now().date_naive())
}

fn date(day: NaiveDate) -> Date {
    Date {
        year: day.year(),
        month: day.month(),
        day: day.day(),
    }
}

fn naive(day: Date) -> NaiveDate {
    NaiveDate::from_ymd_opt(day.year, day.month, day.day).unwrap_or_default()
}

fn last_day(month: Month) -> Date {
    month.first_day().add_days(month.days() as i32 - 1)
}

/// What's in order by day and time, with each series once a day, where it's first.
fn batches(coming: &[Coming]) -> Vec<Batch<'_>> {
    let mut all: Vec<Batch> = vec![];
    for one in coming {
        let today = |batch: &&mut Batch| batch.0[0].day == one.day;
        let mut today = all.iter_mut().rev().take_while(today);
        let same = today.find(|batch| batch.0[0].title.id == one.title.id);
        match same {
            Some(batch) => batch.0.push(one),
            None => all.push(Batch(vec![one])),
        }
    }
    all
}

impl<'a> Batch<'a> {
    fn first(&self) -> &'a Coming {
        self.0[0]
    }

    /// The one to go to: the first that's still to be watched.
    fn next(&self) -> &'a Coming {
        let left = self.0.iter().find(|one| !one.watched);
        left.copied().unwrap_or(self.first())
    }

    fn watched(&self) -> bool {
        self.0.iter().all(|one| one.watched)
    }

    fn says(&self) -> String {
        let (first, last) = (self.first(), self.0[self.0.len() - 1]);
        let (season, number) = (first.season, first.number);
        if self.0.len() == 1 {
            let place = format!("S{season} E{number}");
            // "Episode 5" says nothing more.
            let named = !first.name.is_empty() && first.name != format!("Episode {number}");
            return if named {
                format!("{place} · {}", first.name)
            } else {
                place
            };
        }
        let many = self.0.len();
        if last.season == season && last.number + 1 == number + many as u32 {
            format!("S{season} E{number} to E{} · {many} episodes", last.number)
        } else {
            format!("S{season} E{number} and {} more", many - 1)
        }
    }
}

impl Default for Days {
    fn default() -> Self {
        Self {
            month: today().month_of(),
            day: None,
            seen: Calendar::default(),
            page: ScrollHandle::new(),
            list: ScrollHandle::new(),
        }
    }
}

impl Days {
    fn loading(&self) -> bool {
        self.seen.loading
    }

    /// Where the list begins.
    fn from(&self) -> Date {
        let first = self.month.first_day();
        let now = today();
        self.day.unwrap_or(if now.month_of() == self.month {
            now
        } else {
            first
        })
    }

    fn back_to_the_top(&self) {
        self.page.set_offset(gpui::Point::default());
        self.list.set_offset(gpui::Point::default());
    }
}

/// The page of it.
pub struct CalendarPage {
    shared: Shared,
    calendar: Days,
}

impl EventEmitter<Wants> for CalendarPage {}

impl CalendarPage {
    pub fn new(shared: &Shared) -> Self {
        Self {
            shared: shared.clone(),
            calendar: Days::default(),
        }
    }

    /// For somebody else's series.
    pub fn begin_again(&mut self) {
        self.calendar = Days::default();
    }

    pub fn loading(&self) -> bool {
        self.calendar.loading()
    }

    pub fn open(&mut self) {
        self.shared.bridge.open_calendar();
        self.read();
    }

    pub fn read(&mut self) {
        let month = self.calendar.month;
        let (first, last) = (naive(month.first_day()), naive(last_day(month)));
        self.calendar.seen = self.shared.bridge.read(|model| model.coming(first, last));
    }

    fn show_month(&mut self, month: Month, day: Option<Date>, cx: &mut Context<Self>) {
        self.calendar.month = month;
        self.calendar.day = day;
        self.calendar.back_to_the_top();
        self.read();
        cx.notify();
    }

    /// In place of the whole page, where no month would have anything.
    fn nothing_comes(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let icon = || Icon::new(IconName::Calendar);
        if let Some(why) = &self.calendar.seen.trouble {
            let empty = EmptyState::new("The calendar isn't there").icon(icon());
            let again = Button::new("again")
                .variant(ButtonVariant::Outline)
                .child("Try again")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open();
                    cx.notify();
                }));
            return Some(
                empty
                    .description(why.clone())
                    .child(again)
                    .into_any_element(),
            );
        }
        if self.shared.bridge.read(|model| model.has_series()) {
            return None;
        }
        let discover = Button::new("to-discover")
            .variant(ButtonVariant::Outline)
            .child("Discover")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Wants::Go(Page::Discover))));
        Some(
            EmptyState::new("No series to follow yet")
                .icon(icon())
                .description(
                    "Put a series in your library, and its episodes are here on their days.",
                )
                .child(discover)
                .into_any_element(),
        )
    }

    fn calendar_head(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let month = self.calendar.month;
        let name = format_month(month, &cx.locale().locale, NameStyle::Long);
        let to = |id: &'static str, label: &'static str, icon: IconName, by: i32| {
            let button = icon_button(id, label, Icon::new(icon)).on_click(
                cx.listener(move |this, _, _, cx| this.show_month(month.add(by), None, cx)),
            );
            hint(id, label, button)
        };
        let link = self.shared.bridge.read(|model| model.calendar_link());
        let now = today().month_of();
        let away = month != now || self.calendar.day.is_some();
        div()
            .h(px(HEAD))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .text(TextSize::Lg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(div().flex_1())
            .children(away.then(|| {
                Button::new("today")
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .child("Today")
                    .on_click(cx.listener(move |this, _, _, cx| this.show_month(now, None, cx)))
            }))
            .children(link.map(|link| {
                let button = icon_button("calendar-link", "Copy its link", Icon::path("link.svg"))
                    .on_click(move |_, window, cx| copy_link(&link, window, cx));
                hint("calendar-link", "Copy its link, for a calendar app", button)
            }))
            .child(to(
                "month-before",
                "Month before",
                IconName::ChevronLeft,
                -1,
            ))
            .child(to("month-after", "Month after", IconName::ChevronRight, 1))
    }

    fn month(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let line = t.tint.color(0.06);
        let month = self.calendar.month;
        let locale = cx.locale().locale;
        let starts = week_start(&locale);
        let first = month.first_day().week_start(starts);
        let weeks = (first.days_until(last_day(month)) + 7) / 7;
        let view = window.viewport_size();
        let room = f32::from(view.width) - LIST - 2.0 * MARGIN - 24.0;
        let wide = room / 7.0;
        let left = f32::from(view.height) - TOP - 12.0 - HEAD - 28.0 - MARGIN;
        let high = (left / weeks as f32).clamp(88.0, 320.0).floor();
        let mut names = weekday_names(&locale, NameStyle::Short);
        names.rotate_left(starts as usize);
        let all = batches(&self.calendar.seen.coming);
        let now = today();
        let from = self.calendar.day;
        // As high as there's room for, and two of them beside each other.
        let across = ((high - 48.0) / 1.5).min((wide - 16.0 - 4.0) / 2.0).floor();
        let poster = size(px(across), px((across * 1.5).floor()));
        let fit = ((wide - 16.0 + 4.0) / (across + 4.0)).floor() as usize;
        let mut cells = vec![];
        for at in 0..weeks * 7 {
            let day = first.add_days(at);
            let mut cell = div()
                .flex_1()
                .min_w_0()
                .h(px(high))
                .border_t_1()
                .border_color(line);
            if day.month_of() != month {
                cells.push(cell.into_any_element());
                continue;
            }
            let of_it: Vec<_> = all
                .iter()
                .filter(|batch| date(batch.first().day) == day)
                .collect();
            let shown = if of_it.len() > fit {
                fit.saturating_sub(1)
            } else {
                of_it.len()
            };
            let pictures: Vec<_> = of_it[..shown]
                .iter()
                .map(|batch| {
                    let one = batch.first();
                    let link = one.title.poster.as_ref().or(one.still.as_ref());
                    let look = link
                        .map(|link| look(&self.shared.art, link, poster, window, cx))
                        .unwrap_or(Look::Missing);
                    let name = SharedString::from(format!("picture {}", one.video));
                    let picture = waits::picture(name, look, poster, round_inside(cx), cx);
                    div()
                        .relative()
                        .flex_none()
                        .w(poster.width)
                        .h(poster.height)
                        .when(batch.watched(), |picture| picture.opacity(0.4))
                        .child(picture)
                })
                .collect();
            let more = of_it.len() - shown;
            let picked = from == Some(day);
            let number = div()
                .size(px(24.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text(TextSize::Sm)
                .tabular_nums()
                .map(|number| {
                    if day == now {
                        number
                            .bg(t.primary.color(1.0))
                            .text_color(t.primary_foreground.color(1.0))
                    } else if day < now {
                        number.text_color(muted)
                    } else {
                        number
                    }
                })
                .child(day.day.to_string());
            let says = match of_it.len() {
                0 => format_date(day, &locale, DateStyle::Long),
                many => format!("{}, {many}", format_date(day, &locale, DateStyle::Long)),
            };
            cell =
                cell.child(
                    div()
                        .id(("day", day.day as usize))
                        .pressable(says, cx)
                        .size_full()
                        .p(px(8.0))
                        .rounded(round(cx))
                        .when(picked, |cell| cell.bg(t.primary.color(0.15)))
                        .when(!picked, |cell| cell.hover(|s| s.bg(t.tint.color(0.05))))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(number)
                        .child(div().flex().gap(px(4.0)).children(pictures).children(
                            (more > 0).then(|| {
                                div()
                                    .h(poster.height)
                                    .px(px(4.0))
                                    .flex()
                                    .items_center()
                                    .text(TextSize::Xs)
                                    .text_color(muted)
                                    .child(format!("+{more}"))
                            }),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let day = (!picked).then_some(day);
                            this.show_month(month, day, cx);
                        })),
                );
            cells.push(cell.into_any_element());
        }
        let mut cells = cells.into_iter();
        let rows = (0..weeks).map(|_| div().flex().children(cells.by_ref().take(7)));
        let rows: Vec<_> = rows.collect();
        div()
            .child(
                div()
                    .h(px(28.0))
                    .flex()
                    .children(names.into_iter().map(|name| {
                        div()
                            .flex_1()
                            .pl(px(12.0))
                            .text(TextSize::Xs)
                            .text_color(muted)
                            .child(name)
                    })),
            )
            .children(rows)
    }

    /// Day after day, from today or the one that's picked to the end of the month.
    fn what_comes(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let locale = cx.locale().locale;
        let calendar = &self.calendar;
        let (from, month, now) = (calendar.from(), calendar.month, today());
        let names = weekday_names(&locale, NameStyle::Long);
        // Beside the month they're under each other; alone they have the width of two.
        let beside = window.viewport_size().width >= px(BESIDE);
        let mut days: Vec<Div> = vec![];
        let mut day = None;
        for (at, batch) in batches(&calendar.seen.coming).iter().enumerate() {
            let on = date(batch.first().day);
            if on < from {
                continue;
            }
            if day != Some(on) {
                let name = match now.days_until(on) {
                    0 => "Today".to_owned(),
                    1 => "Tomorrow".to_owned(),
                    -1 => "Yesterday".to_owned(),
                    _ => names[on.day_of_week() as usize].clone(),
                };
                let head = div()
                    .h(px(DAY))
                    .flex()
                    .items_baseline()
                    .gap(px(8.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(
                        div()
                            .text(TextSize::Xs)
                            .text_color(muted)
                            .child(format_date(on, &locale, DateStyle::Day)),
                    );
                days.push(div().min_w_0().child(head));
                day = Some(on);
            }
            let one = self.one_that_comes(at, batch, window, cx);
            if let Some(last) = days.pop() {
                days.push(last.child(one));
            }
        }
        if days.is_empty() && calendar.seen.loading {
            // How many days, and how many on each, isn't known: as many with one as there's room
            // for, which isn't yet a list to scroll.
            let room = f32::from(window.viewport_size().height) - TOP - HEAD - MARGIN;
            let across = if beside { 1 } else { 2 };
            let some = (room / (DAY + ROW + DAYS_APART)).max(1.0) as usize * across;
            days.extend((0..some).map(|at| waiting(at, cx)));
        }
        if days.is_empty() {
            let next = month.add(1);
            let says = if from == month.first_day() {
                "Nothing comes out this month"
            } else {
                "Nothing more this month"
            };
            let next = Button::new("next-month")
                .variant(ButtonVariant::Outline)
                .child(format_month(next, &locale, NameStyle::Long))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.show_month(next, None, cx);
                }));
            return div().child(EmptyState::new(says).child(next));
        }
        div()
            .grid()
            .grid_cols(if beside { 1 } else { 2 })
            .gap_x(px(32.0))
            .gap_y(px(DAYS_APART))
            .children(days)
    }

    fn one_that_comes(
        &self,
        at: usize,
        batch: &Batch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.theme().tokens;
        let muted = t.muted_foreground.color(1.0);
        let one = batch.next();
        let area = STILL;
        let link = one.still.as_ref().or(one.title.poster.as_ref());
        let still = link
            .map(|link| look(&self.shared.art, link, area, window, cx))
            .unwrap_or(Look::Missing);
        let time = one.time.filter(|_| !one.out);
        let (title, video) = (one.title.clone(), one.video.clone());
        let row = laid(div().id(("coming", at)), at)
            .pressable(format!("{}, {}", one.title.name, batch.says()), cx)
            .rounded(round(cx))
            .hover(|s| s.bg(t.tint.color(0.07)))
            .child(
                still_laid()
                    .child(waits::picture("still", still, area, round_inside(cx), cx))
                    .children(batch.watched().then(|| tick().top(px(4.0)).right(px(4.0)))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(one.title.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text(TextSize::Sm)
                            .text_color(muted)
                            .child(batch.says()),
                    )
                    .children(time.map(|time| {
                        div()
                            .text(TextSize::Xs)
                            .text_color(muted)
                            .child(time_of_day(time))
                    })),
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(Wants::Open(title.clone(), Some(video.clone())));
            }));
        with_menu(
            SharedString::from(format!("coming-menu {at}")),
            round(cx),
            true,
            // The stills' edge lines up with the days above them.
            div().mx(px(-8.0)).child(row).into_any_element(),
            title_menu(&self.shared.titles, &one.title, None),
            cx,
        )
    }
}

fn laid<E: Styled + InteractiveElement>(row: E, at: usize) -> E {
    row.debug_selector(move || format!("coming-{at}"))
        .p(px(8.0))
        .flex()
        .items_center()
        .gap(px(12.0))
}

fn still_laid() -> Div {
    let still = div().relative().flex_none();
    still.w(STILL.width).h(STILL.height)
}

/// In place of a day with one episode.
fn waiting(at: usize, cx: &App) -> Div {
    let line = |n: &str, wide: f32, high: f32| {
        waits::words(SharedString::from(format!("coming-{n}-{at}")), wide, high)
    };
    let some = (at * 43 % 60) as f32;
    let still = Skeleton::new(("coming-still", at));
    let row = laid(div(), at)
        .child(still_laid().child(still.size_full().rounded(round_inside(cx))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(line("name", 90.0 + some, waits::BODY))
                .child(line("says", 130.0, TextSize::Sm.line_height()))
                .child(line("time", 48.0, TextSize::Xs.line_height())),
        );
    div()
        .min_w_0()
        .child(div().h(px(DAY)).child(line("day", 84.0, waits::BODY)))
        .child(div().mx(px(-8.0)).child(row))
}

impl Drawn for CalendarPage {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(empty) = self.nothing_comes(cx) {
            return alone(empty);
        }
        let view = window.viewport_size();
        let beside = view.width >= px(BESIDE);
        let head = self.calendar_head(cx);
        let foot = self.shared.now.foot();
        let list = self.what_comes(window, cx);
        if !beside {
            return ScrollArea::new("calendar")
                .track_scroll(&self.calendar.page)
                .size_full()
                .child(
                    div()
                        .pt(px(TOP + 12.0))
                        .pb(foot)
                        .px(px(MARGIN))
                        .child(head)
                        .child(list),
                )
                .into_any_element();
        }
        let month = self.month(window, cx);
        div()
            .size_full()
            .flex()
            .child(
                div().flex_1().min_w_0().child(
                    ScrollArea::new("calendar")
                        .track_scroll(&self.calendar.page)
                        .size_full()
                        .child(
                            div()
                                .pt(px(TOP + 12.0))
                                .pb(px(MARGIN))
                                .pl(px(MARGIN))
                                .pr(px(24.0))
                                .child(head)
                                .child(month),
                        ),
                ),
            )
            .child(
                ScrollArea::new("coming")
                    .track_scroll(&self.calendar.list)
                    .flex_none()
                    .h_full()
                    .w(px(LIST + MARGIN))
                    .child(div().pt(px(TOP + 24.0)).pb(foot).pr(px(MARGIN)).child(list)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use bridge::Title;
    use gpui::AppContext;

    use super::*;
    use crate::stage::{self, Only, Stage};

    #[test]
    fn a_series_is_once_a_day() {
        let one = |title: &str, day, season, number, watched| Coming {
            title: Title {
                id: title.into(),
                name: title.into(),
                ..Title::default()
            },
            video: format!("{title}:{season}:{number}"),
            name: format!("Episode {number}"),
            season,
            number,
            still: None,
            day: NaiveDate::from_ymd_opt(2026, 12, day).unwrap(),
            time: None,
            out: true,
            watched,
        };
        let all = [
            one("a", 1, 1, 1, true),
            one("b", 1, 3, 7, false),
            one("a", 1, 1, 2, false),
            one("a", 1, 1, 3, false),
            one("a", 2, 1, 4, true),
        ];
        let all = batches(&all);
        let says: Vec<_> = all.iter().map(Batch::says).collect();
        assert_eq!(says, ["S1 E1 to E3 · 3 episodes", "S3 E7", "S1 E4"]);
        assert_eq!(all[0].next().number, 2);
        assert!(!all[0].watched() && all[2].watched());
    }

    #[gpui::test]
    fn what_comes_is_where_something_stood_for_it(cx: &mut gpui::TestAppContext) {
        let known = Rc::new(Cell::new(false));
        let asked = known.clone();
        // The list alone: the made-up account follows no series.
        let mut stage = Stage::new(cx, move |shared, _, cx| {
            let page = cx.new(|_| CalendarPage::new(shared));
            Only(Box::new(move |window, cx| {
                page.update(cx, |page, cx| {
                    let one = Coming {
                        title: stage::title("tt1", "series", "Paper Harbour"),
                        video: "tt1:1:1".into(),
                        name: "One".into(),
                        season: 1,
                        number: 1,
                        still: None,
                        day: Local::now().date_naive(),
                        time: chrono::NaiveTime::from_hms_opt(20, 0, 0),
                        out: false,
                        watched: false,
                    };
                    page.calendar.seen = Calendar {
                        coming: asked.get().then_some(one).into_iter().collect(),
                        loading: true,
                        trouble: None,
                    };
                    page.what_comes(window, cx).into_any_element()
                })
            }))
        });
        for wide in [2560.0, 720.0] {
            stage.resize(wide);
            known.set(false);
            stage.change(|_, _, cx| cx.notify());
            let before = stage.places(&["coming-0"]);
            known.set(true);
            stage.change(|_, _, cx| cx.notify());
            assert_eq!(stage.places(&["coming-0"]), before, "at {wide}");
        }
    }
}
