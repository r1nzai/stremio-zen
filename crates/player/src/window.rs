//! The window mpv's picture is in: behind the app's own, always exactly under it.
//!
//! GPUI on Windows can't show another renderer's picture inside its window. So while something
//! plays the app's window is see-through, and this one lies under it: no frame, no taskbar button,
//! never focused, never clicked. To whoever watches there's one window, and it's the app's: its
//! title bar, its snapping, its fullscreen, its place in Alt+Tab.
//!
//! It holds together by hearing. A subclass on the app's window hears each move, raise and hide as
//! it happens, and this one goes along in the same breath. What Windows tells the app's window
//! nothing about is heard from the system: another window that was put between the two, and a
//! virtual desktop that was left.
//!
//! The app's window isn't *owned* by this one, though Windows would keep the two together then:
//! docks and switchers leave out windows that have an owner, and it's to be in all of them. They
//! show pictures of windows too, and one that's see-through is an empty one: so while the picture
//! is what there is to see, Windows is given a still of it to show ([`VideoWindow::stands_in`]).
//!
//! It can go under another window: the small one over all others that a picture in picture's
//! controls are drawn in ([`VideoWindow::move_under`]). mpv notices nothing of that.

use std::cell::{Cell, RefCell};

use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_NONE,
                DWMWA_FORCE_ICONIC_REPRESENTATION, DWMWA_HAS_ICONIC_BITMAP,
                DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
                DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmGetWindowAttribute,
                DwmInvalidateIconicBitmaps, DwmSetIconicLivePreviewBitmap, DwmSetIconicThumbnail,
                DwmSetWindowAttribute,
            },
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLACK_BRUSH, ClientToScreen,
                CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetStockObject, HBITMAP, HBRUSH,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, EVENT_OBJECT_CLOAKED,
                EVENT_OBJECT_REORDER, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, GW_HWNDNEXT,
                GWL_STYLE, GetClientRect, GetCursorPos, GetWindow, GetWindowLongPtrW,
                GetWindowRect, HTCLIENT, HTTRANSPARENT, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic,
                IsWindowVisible, IsZoomed, PostMessageW, RegisterClassW, SW_HIDE, SWP_HIDEWINDOW,
                SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetCursor,
                SetWindowPos, ShowWindow, WINEVENT_OUTOFCONTEXT, WM_ACTIVATE,
                WM_DWMSENDICONICLIVEPREVIEWBITMAP, WM_DWMSENDICONICTHUMBNAIL, WM_MOUSEMOVE,
                WM_NCDESTROY, WM_NCHITTEST, WM_SETCURSOR, WM_SIZING, WM_WINDOWPOSCHANGED,
                WMSZ_BOTTOM, WMSZ_BOTTOMLEFT, WMSZ_LEFT, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT,
                WNDCLASSW, WS_CAPTION, WS_CLIPCHILDREN, WS_DISABLED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_POPUP, WindowFromPoint,
            },
        },
    },
    core::{Result, w},
};

const SUBCLASS: usize = 0x5a45_4e56;
/// How wide a window that floats can be made, at 96 dots an inch.
const NARROWEST: i32 = 240;
const WIDEST: i32 = 1600;

/// The picture's window, under the app's until it's dropped. It belongs to the thread that made
/// it, which must be the app window's.
pub struct VideoWindow {
    inner: Box<Inner>,
    _hears: Hears,
}

struct Inner {
    /// The one it's under.
    app: Cell<HWND>,
    video: HWND,
    /// How many times as wide as high a window that floats is kept.
    shape: Cell<Option<f32>>,
    placed: Cell<Option<Placed>>,
    no_pointer: Cell<bool>,
    part: Cell<Option<Part>>,
    /// Asks for a still of the picture. None while the app's window shows itself.
    stills: RefCell<Option<Box<dyn Fn()>>>,
    /// What Windows waits for: no larger than this for a switcher, and one as large as the window.
    wants: Cell<Wants>,
    /// It has had one since it was last told that they're old.
    has: Cell<bool>,
}

#[derive(Clone, Copy, Default)]
struct Wants {
    small: Option<Size>,
    whole: bool,
}

/// Width and height, in pixels.
type Size = (i32, i32);

/// A picture as Windows takes it: rows from the top, each pixel blue, green, red and opaque.
#[derive(Clone, Debug)]
pub struct Still {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

/// What the system says of windows that aren't this thread's, for as long as it's held.
struct Hears(Vec<HWINEVENTHOOK>);

thread_local! {
    /// The pictures' windows of this thread, for what's heard.
    static THERE: RefCell<Vec<*const Inner>> = const { RefCell::new(vec![]) };
}

/// A part of the app's window, from its top left corner, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, PartialEq)]
struct Placed {
    at: RECT,
    round: bool,
}

impl VideoWindow {
    /// Under `app`, a top-level window of this thread.
    pub fn under(app: isize) -> Result<Self> {
        let app = HWND(app as *mut _);
        // SAFETY: plain window calls on this thread's windows. `inner` is boxed, so the pointer the
        // subclass keeps stays good; `drop` removes the subclass before the box goes.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = w!("StremioZenVideo");
            // Fails when it's registered already, which is as good.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(video_proc),
                hInstance: instance,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                lpszClassName: class,
                ..Default::default()
            });
            let video = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("Stremio Zen video"),
                // Disabled: whatever reaches it goes through to nobody.
                WS_POPUP | WS_CLIPCHILDREN | WS_DISABLED,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )?;
            attribute(video, DWMWA_BORDER_COLOR, &DWMWA_COLOR_NONE);
            // It must come and go with the app's window, not fade by itself.
            attribute(video, DWMWA_TRANSITIONS_FORCEDISABLED, &1i32);
            let inner = Box::new(Inner {
                app: Cell::new(app),
                video,
                shape: Cell::new(None),
                placed: Cell::new(None),
                no_pointer: Cell::new(false),
                part: Cell::new(None),
                stills: RefCell::new(None),
                wants: Cell::default(),
                has: Cell::new(false),
            });
            if let Err(error) = inner.take_hold(app) {
                let _ = DestroyWindow(video);
                return Err(error);
            }
            inner.follow();
            THERE.with_borrow_mut(|there| there.push(&raw const *inner));
            Ok(Self {
                inner,
                _hears: Hears::new(),
            })
        }
    }

    /// For mpv's `wid`.
    pub fn handle(&self) -> isize {
        self.inner.video.0 as isize
    }

    /// Leaves the window it's under for `app`, another one of this thread. With a `shape`, which is
    /// how many times as wide as high it is, `app` floats over all other windows, and keeps that
    /// shape and rounded corners however it's sized.
    pub fn move_under(&self, app: isize, shape: Option<f32>) -> Result<()> {
        let app = HWND(app as *mut _);
        let inner = &self.inner;
        self.stands_in(None);
        inner.let_go();
        inner.part.set(None);
        inner.no_pointer.set(false);
        inner.placed.set(None);
        inner.app.set(app);
        self.keep_shape(shape);
        // SAFETY: plain window calls on this thread's windows.
        unsafe {
            let above = if shape.is_some() {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            let stay = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            SetWindowPos(inner.video, Some(above), 0, 0, 0, 0, stay)?;
            if shape.is_some() {
                attribute(app, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND);
            }
            inner.take_hold(app)?;
        }
        inner.follow();
        Ok(())
    }

    /// The picture has another shape now. Only for a window that floats.
    pub fn keep_shape(&self, shape: Option<f32>) {
        let shape = shape.map(|shape| shape.clamp(0.2, 5.0));
        self.inner.shape.set(shape);
    }

    /// Keeps it under `part` of the app's window from now on, or under all of it.
    pub fn place(&self, part: Option<Part>) {
        if self.inner.part.replace(part) != part {
            self.inner.follow();
        }
    }

    /// Has Windows show stills of the picture wherever it shows small pictures of windows, as in
    /// Alt+Tab: the app's own is empty while the picture shows through it. `ask` is called for
    /// each, for [`give`](Self::give) to bring it. None when the app's window shows itself again.
    pub fn stands_in(&self, ask: Option<Box<dyn Fn()>>) {
        let inner = &self.inner;
        let (on, was) = (ask.is_some(), inner.stills.borrow().is_some());
        *inner.stills.borrow_mut() = ask;
        if on == was {
            return;
        }
        inner.wants.set(Wants::default());
        inner.has.set(false);
        let (app, on) = (inner.app.get(), i32::from(on));
        // SAFETY: both take a BOOL.
        unsafe {
            attribute(app, DWMWA_HAS_ICONIC_BITMAP, &on);
            attribute(app, DWMWA_FORCE_ICONIC_REPRESENTATION, &on);
        }
    }

    pub fn has_stills(&self) -> bool {
        self.inner.stills.borrow().is_some()
    }

    /// How large the stills are to be that Windows waits for: one of no more than the first size,
    /// for a switcher, and one of exactly the second, for the window's own place.
    pub fn wanted(&self) -> (Option<Size>, Option<Size>) {
        let wants = self.inner.wants.take();
        let mut inside = RECT::default();
        // SAFETY: a query.
        let _ = unsafe { GetClientRect(self.inner.app.get(), &mut inside) };
        let some = |size: &Size| size.0 > 0 && size.1 > 0;
        let whole = wants.whole.then_some((inside.right, inside.bottom));
        (wants.small.filter(some), whole.filter(some))
    }

    /// The stills that were [`wanted`](Self::wanted).
    pub fn give(&self, small: Option<&Still>, whole: Option<&Still>) {
        // It shows itself again meanwhile.
        if !self.has_stills() {
            return;
        }
        let app = self.inner.app.get();
        for (still, is_small) in [(small, true), (whole, false)] {
            let Some(bitmap) = still.and_then(bitmap) else {
                continue;
            };
            // SAFETY: Windows copies the bitmap, which is ours to delete.
            let given = unsafe {
                let given = if is_small {
                    DwmSetIconicThumbnail(app, bitmap, 0)
                } else {
                    DwmSetIconicLivePreviewBitmap(app, bitmap, None, 0)
                };
                let _ = DeleteObject(bitmap.into());
                given
            };
            match given {
                Ok(()) => self.inner.has.set(true),
                Err(error) => tracing::warn!("Windows didn't take a still: {error}"),
            }
        }
    }

    /// The picture has gone on: the still Windows has is asked for again when it's needed.
    pub fn went_on(&self) {
        if self.has_stills() && self.inner.has.replace(false) {
            // SAFETY: plain.
            let _ = unsafe { DwmInvalidateIconicBitmaps(self.inner.app.get()) };
        }
    }

    /// Looks whether it still lies where it should. Moves and other windows are heard of by itself;
    /// this is for what nobody tells, and costs nothing when there's nothing to do.
    pub fn stay(&self) {
        self.inner.follow();
    }

    /// Hides the pointer over the app's window, or gives it back.
    pub fn hide_pointer(&self, hide: bool) {
        if self.inner.no_pointer.replace(hide) == hide {
            return;
        }
        let app = self.inner.app.get();
        // SAFETY: queries, no cursor (which is one that's allowed), and a message to our own window.
        unsafe {
            let mut at = POINT::default();
            // Over another window, the pointer is that one's.
            if GetCursorPos(&mut at).is_err() || WindowFromPoint(at) != app {
                return;
            }
            if hide {
                SetCursor(None);
            } else {
                // GPUI answers it with the pointer it wants. Without, it would come back only at the
                // move after this one.
                let on = LPARAM(HTCLIENT as isize | (WM_MOUSEMOVE as isize) << 16);
                let _ = PostMessageW(Some(app), WM_SETCURSOR, WPARAM(app.0 as usize), on);
            }
        }
    }
}

impl Drop for VideoWindow {
    fn drop(&mut self) {
        let own = &raw const *self.inner;
        THERE.with_borrow_mut(|there| there.retain(|one| *one != own));
        self.stands_in(None);
        self.inner.let_go();
        // SAFETY: this thread's own window.
        let _ = unsafe { DestroyWindow(self.inner.video) };
    }
}

impl Hears {
    fn new() -> Self {
        let kinds = [
            // Another window came to the front, or was put somewhere among the others.
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER),
            // Another virtual desktop is shown.
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        // SAFETY: called on this thread as it reads its messages, until it's unhooked.
        let hooks = kinds.map(|(from, to)| unsafe {
            SetWinEventHook(from, to, None, Some(heard), 0, 0, WINEVENT_OUTOFCONTEXT)
        });
        // One that can't be had is missed only where another window comes between.
        Self(
            hooks
                .into_iter()
                .filter(|hook| !hook.is_invalid())
                .collect(),
        )
    }
}

impl Drop for Hears {
    fn drop(&mut self) {
        for hook in &self.0 {
            // SAFETY: hooked by this thread.
            let _ = unsafe { UnhookWinEvent(*hook) };
        }
    }
}

unsafe extern "system" fn heard(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let there = THERE.with_borrow(Vec::clone);
    for one in there {
        // SAFETY: what's in the list is alive: it's taken out before it goes, on this thread.
        unsafe { &*one }.follow();
    }
}

fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: a query, into a place of ours that's as large as it says.
    let known = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    known.is_ok() && cloaked != 0
}

impl Inner {
    /// Hears `app`'s moves.
    ///
    /// # Safety
    /// This must stay where it is until `let_go`.
    unsafe fn take_hold(&self, app: HWND) -> Result<()> {
        let kept = &raw const *self as usize;
        // SAFETY: the caller's.
        if unsafe { SetWindowSubclass(app, Some(app_proc), SUBCLASS, kept) }.as_bool() {
            // Windows would have it shrink and grow by itself, away from a picture that's already
            // there: the two do it at once, together.
            // SAFETY: it takes a BOOL.
            unsafe { attribute(app, DWMWA_TRANSITIONS_FORCEDISABLED, &1i32) };
            Ok(())
        } else {
            Err(windows::core::Error::from_thread())
        }
    }

    fn let_go(&self) {
        // SAFETY: undoes `take_hold`. A window that has gone meanwhile makes it do nothing.
        let _ = unsafe { RemoveWindowSubclass(self.app.get(), Some(app_proc), SUBCLASS) };
        // SAFETY: as in `take_hold`.
        unsafe { attribute(self.app.get(), DWMWA_TRANSITIONS_FORCEDISABLED, &0i32) };
    }

    /// Whether the picture is the first that's seen below the app's window.
    fn is_next(&self) -> bool {
        let mut at = self.app.get();
        // SAFETY: queries. The order may change meanwhile, so it isn't gone through for ever.
        for _ in 0..1000 {
            let Ok(next) = (unsafe { GetWindow(at, GW_HWNDNEXT) }) else {
                return false;
            };
            if next == self.video {
                return true;
            }
            if unsafe { IsWindowVisible(next) }.as_bool() {
                return false;
            }
            at = next;
        }
        false
    }

    /// How much larger the app's window is than what's inside it.
    fn frame(&self) -> (i32, i32) {
        let app = self.app.get();
        let (mut whole, mut inside) = (RECT::default(), RECT::default());
        // SAFETY: queries, into places of ours.
        let known = unsafe {
            GetWindowRect(app, &mut whole).is_ok() && GetClientRect(app, &mut inside).is_ok()
        };
        if !known {
            return (0, 0);
        }
        (
            whole.right - whole.left - inside.right,
            whole.bottom - whole.top - inside.bottom,
        )
    }

    /// Bends what a window is being sized to into the picture's shape. `edge` is what it's held by.
    fn bend(&self, edge: u32, to: &mut RECT) {
        let Some(shape) = self.shape.get() else {
            return;
        };
        // The picture is what's inside the frame, and most of that isn't seen.
        let (beside, above) = self.frame();
        let (width, height) = (to.right - to.left - beside, to.bottom - to.top - above);
        let by_height = matches!(edge, WMSZ_TOP | WMSZ_BOTTOM);
        let width = if by_height {
            (height as f32 * shape).round() as i32
        } else {
            width
        };
        // SAFETY: a query.
        let dpi = unsafe { GetDpiForWindow(self.app.get()) }.max(96) as i32;
        let width = width.clamp(NARROWEST * dpi / 96, WIDEST * dpi / 96);
        let height = (width as f32 / shape).round() as i32 + above;
        let width = width + beside;
        // Away from the edge that's held.
        if matches!(edge, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT) {
            to.left = to.right - width;
        } else {
            to.right = to.left + width;
        }
        if matches!(edge, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT) {
            to.top = to.bottom - height;
        } else {
            to.bottom = to.top + height;
        }
    }

    /// Puts the picture exactly under the app's window, or away while that isn't shown.
    fn follow(&self) {
        let app = self.app.get();
        // SAFETY: queries and moves of this thread's windows.
        unsafe {
            if !IsWindowVisible(app).as_bool() || IsIconic(app).as_bool() || is_cloaked(app) {
                if self.placed.take().is_some() {
                    let _ = ShowWindow(self.video, SW_HIDE);
                }
                return;
            }
            let mut at = RECT::default();
            let mut corner = POINT::default();
            if GetClientRect(app, &mut at).is_err() || !ClientToScreen(app, &mut corner).as_bool() {
                return;
            }
            at.left += corner.x;
            at.right += corner.x;
            at.top += corner.y;
            at.bottom += corner.y;
            let part = self.part.get();
            if let Some(part) = part {
                at.left += part.x;
                at.top += part.y;
                at.right = at.left + part.width;
                at.bottom = at.top + part.height;
            }
            // Under a part, the app's window itself covers what sticks out. Otherwise,
            // Windows rounds the app's corners unless it fills the screen; square ones under them
            // would stick out.
            let style = GetWindowLongPtrW(app, GWL_STYLE) as u32;
            let floats = self.shape.get().is_some();
            let round = part.is_none()
                && !IsZoomed(app).as_bool()
                && (floats || style & WS_CAPTION.0 == WS_CAPTION.0);
            let next = Placed { at, round };
            let before = self.placed.replace(Some(next));
            if before == Some(next) && self.is_next() {
                return;
            }
            if before.is_none_or(|before| before.round != round) {
                let corners: DWM_WINDOW_CORNER_PREFERENCE = if round {
                    DWMWCP_ROUND
                } else {
                    DWMWCP_DONOTROUND
                };
                attribute(self.video, DWMWA_WINDOW_CORNER_PREFERENCE, &corners);
            }
            let (width, height) = (at.right - at.left, at.bottom - at.top);
            let show = if width > 0 && height > 0 {
                SWP_SHOWWINDOW
            } else {
                SWP_HIDEWINDOW
            };
            let _ = SetWindowPos(
                self.video,
                // Directly below the app's.
                Some(app),
                at.left,
                at.top,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOCOPYBITS | show,
            );
        }
    }
}

fn bitmap(still: &Still) -> Option<HBITMAP> {
    let (width, height) = (still.width, still.height);
    let size = usize::try_from(width).ok()? * usize::try_from(height).ok()? * 4;
    if size == 0 || still.pixels.len() != size {
        return None;
    }
    let about = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Below nothing: rows from the top.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut to = std::ptr::null_mut();
    // SAFETY: `to` then points at as many bytes as the size says, which are ours to fill.
    unsafe {
        let made = CreateDIBSection(None, &about, DIB_RGB_COLORS, &mut to, None, 0).ok()?;
        std::ptr::copy_nonoverlapping(still.pixels.as_ptr(), to.cast::<u8>(), size);
        Some(made)
    }
}

/// # Safety
/// `value` is of the type that `name` takes.
unsafe fn attribute<T>(window: HWND, name: DWMWINDOWATTRIBUTE, value: &T) {
    // SAFETY: the caller's. What an older Windows doesn't know, it refuses, and nothing is lost.
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            name,
            (&raw const *value).cast(),
            size_of::<T>() as u32,
        )
    };
}

unsafe extern "system" fn app_proc(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
    _: usize,
    inner: usize,
) -> LRESULT {
    // SAFETY: `VideoWindow` removes this subclass before it frees what this points at.
    let inner = unsafe { &*(inner as *const Inner) };
    if message == WM_SETCURSOR && inner.no_pointer.get() {
        // SAFETY: as in `hide_pointer`.
        unsafe { SetCursor(None) };
        return LRESULT(1);
    }
    if matches!(
        message,
        WM_DWMSENDICONICTHUMBNAIL | WM_DWMSENDICONICLIVEPREVIEWBITMAP
    ) && let Some(ask) = &*inner.stills.borrow()
    {
        let mut wants = inner.wants.get();
        if message == WM_DWMSENDICONICTHUMBNAIL {
            let (width, height) = ((long.0 >> 16) & 0xffff, long.0 & 0xffff);
            wants.small = Some((width as i32, height as i32));
        } else {
            wants.whole = true;
        }
        inner.wants.set(wants);
        ask();
        return LRESULT(0);
    }
    // SAFETY: GPUI's own handling comes first, so the window is where it will be.
    let result = unsafe { DefSubclassProc(window, message, wide, long) };
    match message {
        WM_WINDOWPOSCHANGED => inner.follow(),
        // Nobody tells of every change of the order. With one that was missed, the controls would
        // stay under the picture: the pointer is what looks for them.
        WM_MOUSEMOVE => inner.follow(),
        // Left for another window: a switcher may be what comes.
        WM_ACTIVATE if inner.has.replace(false) => {
            // SAFETY: plain.
            let _ = unsafe { DwmInvalidateIconicBitmaps(window) };
        }
        WM_SIZING if inner.shape.get().is_some() => {
            // SAFETY: with this message that's what it is, for as long as it's handled.
            inner.bend(wide.0 as u32, unsafe { &mut *(long.0 as *mut RECT) });
            return LRESULT(1);
        }
        WM_NCDESTROY => {
            // SAFETY: the last message there is; Windows asks for this here.
            let _ = unsafe { RemoveWindowSubclass(window, Some(app_proc), SUBCLASS) };
        }
        _ => {}
    }
    result
}

unsafe extern "system" fn video_proc(
    window: HWND,
    message: u32,
    wide: WPARAM,
    long: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // SAFETY: what Windows does by itself.
        _ => unsafe { DefWindowProcW(window, message, wide, long) },
    }
}
