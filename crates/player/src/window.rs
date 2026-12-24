//! The window mpv's picture is in: behind the app's own, always exactly under it.
//!
//! GPUI on Windows can't show another renderer's picture inside its window. So while something
//! plays the app's window is see-through, and this one lies under it: no frame, no taskbar button,
//! never focused, never clicked. To whoever watches there's one window, and it's the app's: its
//! title bar, its snapping, its fullscreen, its place in Alt+Tab.
//!
//! It holds together in two ways. The app's window is *owned* by this one, and Windows keeps an
//! owned window above its owner, with nothing in between. And this one hears each move of the
//! app's window as it happens, by a subclass, and moves in the same breath.
//!
//! It can go under another window: the small one over all others that a picture in picture's
//! controls are drawn in ([`VideoWindow::move_under`]). mpv notices nothing of that.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
                DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
                DWMWCP_ROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
            },
            Gdi::{BLACK_BRUSH, ClientToScreen, GetStockObject, HBRUSH},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_STYLE, GWLP_HWNDPARENT,
                GetClientRect, GetCursorPos, GetWindowLongPtrW, GetWindowRect, HTCLIENT,
                HTTRANSPARENT, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible,
                IsZoomed, PostMessageW, RegisterClassW, SW_HIDE, SWP_HIDEWINDOW, SWP_NOACTIVATE,
                SWP_NOCOPYBITS, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetCursor,
                SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_MOUSEMOVE, WM_NCDESTROY,
                WM_NCHITTEST, WM_SETCURSOR, WM_SIZING, WM_WINDOWPOSCHANGED, WMSZ_BOTTOM,
                WMSZ_BOTTOMLEFT, WMSZ_LEFT, WMSZ_TOP, WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WNDCLASSW,
                WS_CAPTION, WS_CLIPCHILDREN, WS_DISABLED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_POPUP, WindowFromPoint,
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
}

struct Inner {
    /// The one it's under.
    app: Cell<HWND>,
    video: HWND,
    /// Who owned the app's window before.
    owner: Cell<isize>,
    /// How many times as wide as high a window that floats is kept.
    shape: Cell<Option<f32>>,
    placed: Cell<Option<Placed>>,
    no_pointer: Cell<bool>,
    part: Cell<Option<Part>>,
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
                owner: Cell::new(0),
                shape: Cell::new(None),
                placed: Cell::new(None),
                no_pointer: Cell::new(false),
                part: Cell::new(None),
            });
            if let Err(error) = inner.take_hold(app) {
                let _ = DestroyWindow(video);
                return Err(error);
            }
            inner.follow();
            Ok(Self { inner })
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
        // What it's under must let go of its owner first: destroying an owner destroys what it
        // owns.
        self.inner.let_go();
        // SAFETY: this thread's own window.
        let _ = unsafe { DestroyWindow(self.inner.video) };
    }
}

impl Inner {
    /// Owns `app`, and hears its moves.
    ///
    /// # Safety
    /// This must stay where it is until `let_go`.
    unsafe fn take_hold(&self, app: HWND) -> Result<()> {
        // SAFETY: the caller's.
        unsafe {
            let video = self.video.0 as isize;
            self.owner
                .set(SetWindowLongPtrW(app, GWLP_HWNDPARENT, video));
            let kept = &raw const *self as usize;
            if !SetWindowSubclass(app, Some(app_proc), SUBCLASS, kept).as_bool() {
                let error = windows::core::Error::from_thread();
                SetWindowLongPtrW(app, GWLP_HWNDPARENT, self.owner.get());
                return Err(error);
            }
        }
        Ok(())
    }

    fn let_go(&self) {
        let app = self.app.get();
        // SAFETY: undoes `take_hold`. A window that has gone meanwhile makes both do nothing.
        unsafe {
            let _ = RemoveWindowSubclass(app, Some(app_proc), SUBCLASS);
            if IsWindow(Some(app)).as_bool() {
                SetWindowLongPtrW(app, GWLP_HWNDPARENT, self.owner.get());
            }
        }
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
            if !IsWindowVisible(app).as_bool() || IsIconic(app).as_bool() {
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
            if before == Some(next) {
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
    // SAFETY: GPUI's own handling comes first, so the window is where it will be.
    let result = unsafe { DefSubclassProc(window, message, wide, long) };
    match message {
        WM_WINDOWPOSCHANGED => inner.follow(),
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
