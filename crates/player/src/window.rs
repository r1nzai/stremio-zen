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
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_STYLE, GWLP_HWNDPARENT,
                GetClientRect, GetCursorPos, GetWindowLongPtrW, HTCLIENT, HTTRANSPARENT, IsIconic,
                IsWindowVisible, IsZoomed, PostMessageW, RegisterClassW, SW_HIDE, SWP_HIDEWINDOW,
                SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_SHOWWINDOW, SetCursor, SetWindowLongPtrW,
                SetWindowPos, ShowWindow, WM_MOUSEMOVE, WM_NCDESTROY, WM_NCHITTEST, WM_SETCURSOR,
                WM_WINDOWPOSCHANGED, WNDCLASSW, WS_CAPTION, WS_CLIPCHILDREN, WS_DISABLED,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WindowFromPoint,
            },
        },
    },
    core::{Result, w},
};

const SUBCLASS: usize = 0x5a45_4e56;

/// The picture's window, under the app's until it's dropped. It belongs to the thread that made
/// it, which must be the app window's.
pub struct VideoWindow {
    inner: Box<Inner>,
}

struct Inner {
    app: HWND,
    video: HWND,
    /// Who owned the app's window before.
    owner: isize,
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
                app,
                video,
                owner: SetWindowLongPtrW(app, GWLP_HWNDPARENT, video.0 as isize),
                placed: Cell::new(None),
                no_pointer: Cell::new(false),
                part: Cell::new(None),
            });
            let kept = &raw const *inner as usize;
            if !SetWindowSubclass(app, Some(app_proc), SUBCLASS, kept).as_bool() {
                // `inner` is dropped, but it has no Drop of its own: undo by hand.
                SetWindowLongPtrW(app, GWLP_HWNDPARENT, inner.owner);
                let error = windows::core::Error::from_thread();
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
        let app = self.inner.app;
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
        let Inner {
            app, video, owner, ..
        } = *self.inner;
        // SAFETY: as in `under`. The app's window must let go of its owner first: destroying an
        // owner destroys what it owns.
        unsafe {
            let _ = RemoveWindowSubclass(app, Some(app_proc), SUBCLASS);
            SetWindowLongPtrW(app, GWLP_HWNDPARENT, owner);
            let _ = DestroyWindow(video);
        }
    }
}

impl Inner {
    /// Puts the picture exactly under the app's window, or away while that isn't shown.
    fn follow(&self) {
        // SAFETY: queries and moves of this thread's windows.
        unsafe {
            if !IsWindowVisible(self.app).as_bool() || IsIconic(self.app).as_bool() {
                if self.placed.take().is_some() {
                    let _ = ShowWindow(self.video, SW_HIDE);
                }
                return;
            }
            let mut at = RECT::default();
            let mut corner = POINT::default();
            if GetClientRect(self.app, &mut at).is_err()
                || !ClientToScreen(self.app, &mut corner).as_bool()
            {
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
            let style = GetWindowLongPtrW(self.app, GWL_STYLE) as u32;
            let round = part.is_none()
                && !IsZoomed(self.app).as_bool()
                && style & WS_CAPTION.0 == WS_CAPTION.0;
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
                Some(self.app),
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
