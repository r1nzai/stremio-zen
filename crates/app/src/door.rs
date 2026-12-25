//! Where another copy, the setup and Windows' notification area reach this one: a window that's
//! never seen, on a thread of its own. The icon beside the clock belongs to it.

use futures::channel::mpsc::UnboundedReceiver;

/// What was asked at it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Knock {
    /// Show the app, with a link of Stremio's if there is one.
    Open(Option<String>),
    /// What was said last was pressed.
    Said,
    /// The app was started, and works on the same files.
    GiveWay,
    Quit,
}

/// Whose it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Behind {
    /// The app, with its window.
    App,
    /// What stays once that's closed. It has the icon.
    Tray,
}

/// Closed as it's dropped.
pub struct Door {
    #[cfg_attr(not(windows), allow(dead_code))]
    itself: seen::Door,
}

impl Door {
    pub fn open(behind: Behind) -> (Self, UnboundedReceiver<Knock>) {
        let (itself, knocks) = seen::Door::open(behind);
        (Self { itself }, knocks)
    }

    /// Beside the clock, for a while. Nothing without the icon.
    pub fn say(&self, title: &str, text: &str) {
        tracing::info!("said beside the clock");
        self.itself.say(title, text);
    }
}

pub use seen::{HAS_ICON, give_way, hand_over};

#[cfg(not(windows))]
mod seen {
    use super::*;

    pub const HAS_ICON: bool = false;

    pub struct Door {
        _knocks: futures::channel::mpsc::UnboundedSender<Knock>,
    }

    impl Door {
        pub fn open(_: Behind) -> (Self, UnboundedReceiver<Knock>) {
            let (knocks, heard) = futures::channel::mpsc::unbounded();
            (Self { _knocks: knocks }, heard)
        }

        pub fn say(&self, _: &str, _: &str) {}
    }

    pub fn give_way() {}

    pub fn hand_over(_: &str) -> bool {
        false
    }
}

#[cfg(windows)]
mod seen {
    use std::{cell::RefCell, sync::mpsc, thread::JoinHandle};

    use futures::channel::mpsc::{UnboundedSender, unbounded};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
            System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
            UI::{
                Shell::{
                    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_LARGE_ICON,
                    NIIF_RESPECT_QUIET_TIME, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY,
                    NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT, NINF_KEY,
                    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
                },
                WindowsAndMessaging::{
                    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                    DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW,
                    GetSystemMetrics, HICON, IMAGE_ICON, LR_SHARED, LoadImageW, MF_STRING, MSG,
                    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
                    SM_CXICON, SM_CXSMICON, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
                    SetForegroundWindow, SetMenuDefaultItem, TPM_BOTTOMALIGN, TPM_NONOTIFY,
                    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage,
                    WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_COPYDATA, WM_DESTROY,
                    WNDCLASSW, WS_POPUP,
                },
            },
        },
        core::{HSTRING, PCWSTR, w},
    };

    use super::*;

    pub const HAS_ICON: bool = true;

    /// The setup looks for these too.
    const CLASS: PCWSTR = w!("StremioZen::Door");
    const APP: PCWSTR = w!("Stremio Zen's app");
    const TRAY: PCWSTR = w!("Stremio Zen's icon");

    const ICON: u32 = WM_APP + 1;
    const SAY: u32 = WM_APP + 2;
    const LEAVE: u32 = WM_APP + 3;
    const GIVE_WAY: u32 = WM_APP + 4;
    /// What a [`COPYDATASTRUCT`] is, if it's a link: "link".
    const LINK: usize = 0x6c69_6e6b;
    /// No link of Stremio's is longer.
    const LONGEST: usize = 16 * 1024;

    const OPEN: usize = 1;
    const QUIT: usize = 2;

    pub struct Door {
        window: isize,
        words: mpsc::Sender<(String, String)>,
        thread: Option<JoinHandle<()>>,
    }

    struct Inside {
        behind: Behind,
        knocks: UnboundedSender<Knock>,
        words: mpsc::Receiver<(String, String)>,
        /// Windows' message once there's a new taskbar, whose icons are gone.
        taskbar: u32,
    }

    thread_local! {
        static INSIDE: RefCell<Option<Inside>> = const { RefCell::new(None) };
    }

    impl Door {
        pub fn open(behind: Behind) -> (Self, UnboundedReceiver<Knock>) {
            let (knocks, heard) = unbounded();
            let (words, spoken) = mpsc::channel();
            let (tell, told) = mpsc::channel();
            let thread = std::thread::spawn(move || {
                // SAFETY: a plain call.
                let taskbar = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
                INSIDE.set(Some(Inside {
                    behind,
                    knocks,
                    words: spoken,
                    taskbar,
                }));
                let window = make(behind);
                let _ = tell.send(window.0 as isize);
                if !window.is_invalid() {
                    wait_at(window);
                }
                INSIDE.set(None);
            });
            let door = Self {
                window: told.recv().unwrap_or_default(),
                words,
                thread: Some(thread),
            };
            (door, heard)
        }

        pub fn say(&self, title: &str, text: &str) {
            let _ = self.words.send((title.to_owned(), text.to_owned()));
            self.post(SAY);
        }

        fn post(&self, what: u32) {
            let window = HWND(self.window as *mut _);
            // SAFETY: a window that's gone is refused.
            let _ = unsafe { PostMessageW(Some(window), what, WPARAM(0), LPARAM(0)) };
        }
    }

    impl Drop for Door {
        fn drop(&mut self) {
            // The icon goes at once, not when the pointer next comes by.
            self.post(LEAVE);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    fn make(behind: Behind) -> HWND {
        let name = match behind {
            Behind::App => APP,
            Behind::Tray => TRAY,
        };
        // SAFETY: the class and both names are static, and the window is this thread's.
        let made = unsafe {
            let module = GetModuleHandleW(None).unwrap_or_default();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(hear),
                hInstance: module.into(),
                lpszClassName: CLASS,
                ..Default::default()
            });
            // Not a message-only one: those can't be found, and aren't told of a new taskbar.
            let style = WINDOW_EX_STYLE(0);
            let module = Some(module.into());
            CreateWindowExW(
                style, CLASS, name, WS_POPUP, 0, 0, 0, 0, None, None, module, None,
            )
        };
        let window = made.unwrap_or_else(|error| {
            tracing::warn!("nothing can reach this copy: {error}");
            HWND::default()
        });
        if behind == Behind::Tray && !window.is_invalid() {
            put_icon(window);
        }
        window
    }

    fn wait_at(window: HWND) {
        let mut message = MSG::default();
        // SAFETY: the message lives through the calls.
        unsafe {
            while GetMessageW(&raw mut message, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
            }
            let _ = window;
        }
    }

    fn knock(what: Knock) {
        INSIDE.with_borrow(|inside| {
            if let Some(inside) = inside {
                let _ = inside.knocks.unbounded_send(what);
            }
        });
    }

    fn behind() -> Option<Behind> {
        INSIDE.with_borrow(|inside| inside.as_ref().map(|inside| inside.behind))
    }

    fn icon(window: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            ..Default::default()
        }
    }

    fn picture(metric: windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX) -> HICON {
        // SAFETY: the icon is shared, so it's the system's to free.
        unsafe {
            let size = GetSystemMetrics(metric);
            let module = GetModuleHandleW(None).unwrap_or_default();
            let id = PCWSTR(1 as _);
            LoadImageW(Some(module.into()), id, IMAGE_ICON, size, size, LR_SHARED)
                .map(|icon| HICON(icon.0))
                .unwrap_or_default()
        }
    }

    /// As much of `text` as there's room for.
    fn write(text: &str, into: &mut [u16]) {
        let room = into.len() - 1;
        let mut at = 0;
        let mut units = [0; 2];
        for letter in text.chars() {
            let units = letter.encode_utf16(&mut units);
            if at + units.len() > room {
                break;
            }
            into[at..at + units.len()].copy_from_slice(units);
            at += units.len();
        }
        into[at] = 0;
    }

    fn put_icon(window: HWND) {
        let mut data = icon(window);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = ICON;
        data.hIcon = picture(SM_CXSMICON);
        write(crate::desktop::NAME, &mut data.szTip);
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        // SAFETY: the data lives through both calls.
        unsafe {
            // Without a taskbar yet it comes with the message that there's one.
            let _ = Shell_NotifyIconW(NIM_ADD, &raw const data);
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &raw const data);
        }
    }

    fn say_what_waits(window: HWND) {
        let words = INSIDE.with_borrow(|inside| {
            let words = inside.as_ref().map(|inside| inside.words.try_iter().last());
            words.flatten()
        });
        let Some((title, text)) = words else { return };
        let mut data = icon(window);
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | NIIF_RESPECT_QUIET_TIME;
        data.hBalloonIcon = picture(SM_CXICON);
        write(&title, &mut data.szInfoTitle);
        write(&text, &mut data.szInfo);
        // SAFETY: the data lives through the call.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &raw const data) };
    }

    fn show_menu(window: HWND) {
        // SAFETY: the menu is made and destroyed here; its words outlive it.
        let chosen = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let open = HSTRING::from(format!("Open {}", crate::desktop::NAME));
            let _ = AppendMenuW(menu, MF_STRING, OPEN, &open);
            let _ = AppendMenuW(menu, MF_STRING, QUIT, w!("Quit"));
            let _ = SetMenuDefaultItem(menu, OPEN as u32, 0);
            let mut at = POINT::default();
            let _ = GetCursorPos(&raw mut at);
            // Else a press beside the menu wouldn't close it.
            let _ = SetForegroundWindow(window);
            let how = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
            let chosen = TrackPopupMenu(menu, how, at.x, at.y, None, window, None);
            let _ = DestroyMenu(menu);
            chosen.0 as usize
        };
        match chosen {
            OPEN => knock(Knock::Open(None)),
            QUIT => knock(Knock::Quit),
            _ => {}
        }
    }

    /// The link another copy was started with. It's whatever any program sent: read as text, and
    /// looked at like one that a web page has.
    fn link(data: LPARAM) -> Option<String> {
        // SAFETY: with `WM_COPYDATA` Windows itself made the copy that this points to, which lives
        // until the message is answered.
        let bytes = unsafe {
            let data = (data.0 as *const COPYDATASTRUCT).as_ref()?;
            let size = data.cbData as usize;
            if data.dwData != LINK || data.lpData.is_null() || size > LONGEST {
                return None;
            }
            std::slice::from_raw_parts(data.lpData.cast::<u8>(), size)
        };
        String::from_utf8(bytes.to_vec()).ok()
    }

    unsafe extern "system" fn hear(
        window: HWND,
        message: u32,
        first: WPARAM,
        second: LPARAM,
    ) -> LRESULT {
        let has_icon = behind() == Some(Behind::Tray);
        match message {
            ICON if has_icon => match second.0 as u32 & 0xffff {
                NIN_SELECT => knock(Knock::Open(None)),
                // By Enter or Space.
                pressed if pressed == NIN_SELECT | NINF_KEY => knock(Knock::Open(None)),
                NIN_BALLOONUSERCLICK => knock(Knock::Said),
                WM_CONTEXTMENU => show_menu(window),
                _ => {}
            },
            SAY if has_icon => say_what_waits(window),
            GIVE_WAY if has_icon => knock(Knock::GiveWay),
            // From the setup. The app itself is closed by its own window.
            WM_CLOSE => {
                if has_icon {
                    knock(Knock::Quit);
                }
            }
            WM_COPYDATA => {
                let Some(link) = link(second) else {
                    return LRESULT(0);
                };
                knock(Knock::Open(Some(link)));
                return LRESULT(1);
            }
            LEAVE => {
                // SAFETY: the window is this thread's, and there until this.
                let _ = unsafe { DestroyWindow(window) };
            }
            WM_DESTROY => {
                // SAFETY: the data lives through the call.
                unsafe {
                    if has_icon {
                        let _ = Shell_NotifyIconW(NIM_DELETE, &icon(window));
                    }
                    PostQuitMessage(0);
                }
            }
            again if has_icon && again == taskbar() => put_icon(window),
            // SAFETY: what Windows sent, passed on.
            _ => return unsafe { DefWindowProcW(window, message, first, second) },
        }
        LRESULT(0)
    }

    fn taskbar() -> u32 {
        INSIDE.with_borrow(|inside| inside.as_ref().map_or(0, |inside| inside.taskbar))
    }

    fn find(name: PCWSTR) -> Option<HWND> {
        // SAFETY: both names are static.
        unsafe { FindWindowW(CLASS, name) }.ok()
    }

    /// Asks the copy that's only an icon to go.
    pub fn give_way() {
        if let Some(tray) = find(TRAY) {
            // SAFETY: a window that's gone is refused.
            let _ = unsafe { PostMessageW(Some(tray), GIVE_WAY, WPARAM(0), LPARAM(0)) };
        }
    }

    /// Gives `link` to the app that's open, and says whether that's settled. One that's too long
    /// goes nowhere.
    pub fn hand_over(link: &str) -> bool {
        if link.len() > LONGEST {
            return true;
        }
        let Some(app) = find(APP) else { return false };
        let data = COPYDATASTRUCT {
            dwData: LINK,
            cbData: link.len() as u32,
            lpData: link.as_ptr() as *mut _,
        };
        let data = LPARAM(&raw const data as isize);
        // SAFETY: the link outlives the call, which copies it.
        unsafe {
            SendMessageTimeoutW(
                app,
                WM_COPYDATA,
                WPARAM(0),
                data,
                SMTO_ABORTIFHUNG,
                2000,
                None,
            );
        }
        true
    }
}
