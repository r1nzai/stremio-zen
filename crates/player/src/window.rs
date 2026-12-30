//! The window mpv's picture is in: a child of the app's own, under what GPUI draws there.
//!
//! GPUI draws over the child windows of its window, and they show where it draws nothing, if the
//! window isn't opaque. So a film is part of the one window there is: Windows moves, minimizes,
//! rounds and pictures the two as one. All that's to do here is to keep it as large as the window,
//! or in the part of it that's given to it. It's disabled, so the pointer is the app's all over it.
//!
//! It can go into another window: the small one over all others that a picture in picture's
//! controls are drawn in ([`VideoWindow::move_into`]). mpv notices nothing of that.

use std::cell::Cell;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
        UI::{
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GA_ROOT, GetAncestor, GetClientRect, GetCursorPos,
                GetWindowRect, HTCLIENT, HWND_MESSAGE, IsIconic, PostMessageW, SW_HIDE,
                SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOZORDER, SetCursor, SetParent, SetWindowPos,
                ShowWindow, WINDOW_EX_STYLE, WM_DESTROY, WM_MOUSEMOVE, WM_NCDESTROY, WM_SETCURSOR,
                WM_SIZING, WM_WINDOWPOSCHANGED, WMSZ_BOTTOM, WMSZ_BOTTOMLEFT, WMSZ_LEFT, WMSZ_TOP,
                WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WS_CHILD, WS_CLIPCHILDREN, WS_DISABLED, WS_VISIBLE,
                WindowFromPoint,
            },
        },
    },
    core::{Result, w},
};

const SUBCLASS: usize = 0x5a45_4e56;
/// How wide a window that floats can be made, at 96 dots an inch.
const NARROWEST: i32 = 240;
const WIDEST: i32 = 1600;

/// The picture's window, in the app's until it's dropped. It belongs to the thread that made it,
/// which must be the app window's.
pub struct VideoWindow {
    inner: Box<Inner>,
}

struct Inner {
    /// The one it's in. None once that has gone.
    app: Cell<Option<HWND>>,
    video: HWND,
    /// How many times as wide as high a window that floats is kept.
    shape: Cell<Option<f32>>,
    placed: Cell<Option<Part>>,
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

impl VideoWindow {
    /// In `app`, a top-level window of this thread.
    pub fn within(app: isize) -> Result<Self> {
        let app = HWND(app as *mut _);
        // SAFETY: plain window calls on this thread's windows. `inner` is boxed, so the pointer the
        // subclass keeps stays good; `drop` removes the subclass before the box goes.
        unsafe {
            let video = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("Stremio Zen video"),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_DISABLED,
                0,
                0,
                1,
                1,
                Some(app),
                None,
                None,
                None,
            )?;
            let inner = Box::new(Inner {
                app: Cell::new(None),
                video,
                shape: Cell::new(None),
                placed: Cell::new(None),
                no_pointer: Cell::new(false),
                part: Cell::new(None),
            });
            if let Err(error) = inner.take_hold(app) {
                let _ = DestroyWindow(video);
                return Err(error);
            }
            Ok(Self { inner })
        }
    }

    /// For mpv's `wid`.
    pub fn handle(&self) -> isize {
        self.inner.video.0 as isize
    }

    /// Leaves the window it's in for `app`, another one of this thread. With a `shape`, which is
    /// how many times as wide as high it is, `app` floats, and keeps that shape and rounded corners
    /// however it's sized.
    pub fn move_into(&self, app: isize, shape: Option<f32>) -> Result<()> {
        let app = HWND(app as *mut _);
        let inner = &self.inner;
        // SAFETY: plain window calls on this thread's windows.
        unsafe {
            SetParent(inner.video, Some(app))?;
            inner.let_go();
            inner.part.set(None);
            inner.no_pointer.set(false);
            inner.placed.set(None);
            self.keep_shape(shape);
            if shape.is_some() {
                let round = DWMWCP_ROUND;
                // What an older Windows doesn't know, it refuses, and nothing is lost.
                let _ = DwmSetWindowAttribute(
                    app,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    (&raw const round).cast(),
                    size_of_val(&round) as u32,
                );
            }
            inner.take_hold(app)
        }
    }

    /// Another in its place, for another mpv, and this one is left. Two mpvs can't be in one: only
    /// one of them would hear how large it is.
    pub fn another(self) -> Result<Self> {
        let Some(app) = self.inner.app.get() else {
            return Err(windows::core::Error::empty());
        };
        let (shape, part) = (self.inner.shape.get(), self.inner.part.get());
        let no_pointer = self.inner.no_pointer.get();
        self.leave();
        let next = Self::within(app.0 as isize)?;
        next.inner.shape.set(shape);
        next.inner.no_pointer.set(no_pointer);
        next.place(part);
        Ok(next)
    }

    /// Takes it out of sight and leaves it there, for an mpv that may never end: to destroy it
    /// would be to wait for that.
    pub fn leave(self) {
        self.inner.let_go();
        // SAFETY: this thread's own window.
        unsafe {
            let _ = ShowWindow(self.inner.video, SW_HIDE);
            let _ = SetParent(self.inner.video, Some(HWND_MESSAGE));
        }
        std::mem::forget(self);
    }

    /// The picture has another shape now. Only for a window that floats.
    pub fn keep_shape(&self, shape: Option<f32>) {
        let shape = shape.map(|shape| shape.clamp(0.2, 5.0));
        self.inner.shape.set(shape);
    }

    /// Keeps it in `part` of the app's window from now on, or in all of it.
    pub fn place(&self, part: Option<Part>) {
        if self.inner.part.replace(part) != part {
            self.inner.fit();
        }
    }

    /// Hides the pointer over the app's window, or gives it back.
    pub fn hide_pointer(&self, hide: bool) {
        if self.inner.no_pointer.replace(hide) == hide {
            return;
        }
        let Some(app) = self.inner.app.get() else {
            return;
        };
        // SAFETY: queries, no cursor (which is one that's allowed), and a message to our own window.
        unsafe {
            let mut at = POINT::default();
            // Over another window, the pointer is that one's.
            if GetCursorPos(&mut at).is_err() || GetAncestor(WindowFromPoint(at), GA_ROOT) != app {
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
        self.inner.let_go();
        // SAFETY: this thread's own window.
        let _ = unsafe { DestroyWindow(self.inner.video) };
    }
}

impl Inner {
    /// Hears of `app`'s size, and fits it.
    ///
    /// # Safety
    /// This must stay where it is until `let_go`.
    unsafe fn take_hold(&self, app: HWND) -> Result<()> {
        let kept = &raw const *self as usize;
        // SAFETY: the caller's.
        if !unsafe { SetWindowSubclass(app, Some(app_proc), SUBCLASS, kept) }.as_bool() {
            return Err(windows::core::Error::from_thread());
        }
        self.app.set(Some(app));
        self.fit();
        Ok(())
    }

    fn let_go(&self) {
        if let Some(app) = self.app.take() {
            // SAFETY: undoes `take_hold`.
            let _ = unsafe { RemoveWindowSubclass(app, Some(app_proc), SUBCLASS) };
        }
    }

    /// Makes it as large as the window it's in, or as its part of that.
    fn fit(&self) {
        let Some(app) = self.app.get() else {
            return;
        };
        // SAFETY: queries and moves of this thread's windows.
        unsafe {
            // Minimized, a window has no size: the picture waits as it was.
            if IsIconic(app).as_bool() {
                return;
            }
            let mut inside = RECT::default();
            if GetClientRect(app, &mut inside).is_err() {
                return;
            }
            let next = self.part.get().unwrap_or(Part {
                x: 0,
                y: 0,
                width: inside.right,
                height: inside.bottom,
            });
            if self.placed.replace(Some(next)) == Some(next) {
                return;
            }
            let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS;
            let (width, height) = (next.width, next.height);
            let _ = SetWindowPos(self.video, None, next.x, next.y, width, height, how);
        }
    }

    /// How much larger the window it's in is than what's inside that.
    fn frame(&self, app: HWND) -> (i32, i32) {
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

    /// Bends what `app` is being sized to into the picture's `shape`. `edge` is what it's held by.
    fn bend(&self, app: HWND, shape: f32, edge: u32, to: &mut RECT) {
        // The picture is what's inside the frame, and most of that isn't seen.
        let (beside, above) = self.frame(app);
        let (width, height) = (to.right - to.left - beside, to.bottom - to.top - above);
        let by_height = matches!(edge, WMSZ_TOP | WMSZ_BOTTOM);
        let width = if by_height {
            (height as f32 * shape).round() as i32
        } else {
            width
        };
        // SAFETY: a query.
        let dpi = unsafe { GetDpiForWindow(app) }.max(96) as i32;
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
    match message {
        WM_SETCURSOR if inner.no_pointer.get() => {
            // SAFETY: as in `hide_pointer`.
            unsafe { SetCursor(None) };
            return LRESULT(1);
        }
        // The window has its new size by now. Before GPUI draws for it, so that both are new in the
        // same frame.
        WM_WINDOWPOSCHANGED => inner.fit(),
        // The window goes before the film has ended. Its children go right after this message, and
        // mpv, which still draws in this one, mustn't lose it.
        WM_DESTROY => {
            // SAFETY: this thread's own window, which is still there.
            let _ = unsafe { SetParent(inner.video, Some(HWND_MESSAGE)) };
            inner.app.set(None);
        }
        WM_NCDESTROY => {
            // SAFETY: the last message there is; Windows asks for this here.
            let _ = unsafe { RemoveWindowSubclass(window, Some(app_proc), SUBCLASS) };
        }
        _ => {}
    }
    // SAFETY: what was asked for is passed on as it came.
    let result = unsafe { DefSubclassProc(window, message, wide, long) };
    if message == WM_SIZING
        && let Some(shape) = inner.shape.get()
    {
        // SAFETY: with this message that's what it is, for as long as it's handled.
        inner.bend(window, shape, wide.0 as u32, unsafe {
            &mut *(long.0 as *mut RECT)
        });
        return LRESULT(1);
    }
    result
}
