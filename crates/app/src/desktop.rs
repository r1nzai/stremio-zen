//! What makes it an app of the desktop's: one copy at a time, its icon on the window, and words
//! when it can't start.

use std::{
    fs::{File, TryLockError},
    path::Path,
    sync::{LazyLock, Mutex},
    time::Duration,
};

/// The window's title, by which another copy and the setup find it.
pub const NAME: &str = "Stremio Zen";

/// Held for as long as this copy runs. The system lets go of it however that ends.
static LOCK: Mutex<Option<File>> = Mutex::new(None);

/// Whether this is the only copy running on what `folder` keeps: two would write over each
/// other. If not, the other's window comes to the front.
pub fn is_alone(folder: &Path) -> bool {
    let Ok(file) = File::create(folder.join("running")) else {
        // The folder can't be written to, which is told elsewhere.
        return true;
    };
    // One that was just closed may still be writing down where things were.
    for _ in 0..50 {
        match file.try_lock() {
            Ok(()) => {
                *LOCK.lock().expect("lock") = Some(file);
                return true;
            }
            Err(TryLockError::WouldBlock) if window::show_other() => return false,
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(200)),
            // Not every disk can lock.
            Err(TryLockError::Error(_)) => return true,
        }
    }
    tell("Stremio Zen is still closing. Try again in a moment.");
    false
}

/// Before the next version is started.
pub fn let_go() {
    *LOCK.lock().expect("lock") = None;
}

/// Says why it can't start, where there's no window to say it in.
pub fn tell(why: &str) {
    tracing::error!("{why}");
    eprintln!("{why}");
    window::tell(why);
}

pub use window::{installed_version, wear_icon};

/// A time of day as the system's own clock has it: `21:05`, or `9:05 PM`.
pub fn time_of_day(time: chrono::NaiveTime) -> String {
    static WHOLE_DAY: LazyLock<bool> = LazyLock::new(window::counts_the_whole_day);
    let format = if *WHOLE_DAY { "%H:%M" } else { "%-I:%M %p" };
    time.format(format).to_string()
}

#[cfg(not(windows))]
mod window {
    pub fn show_other() -> bool {
        false
    }
    pub fn tell(_: &str) {}
    pub fn wear_icon(_: &gpui::Window) {}
    pub fn installed_version(_: &std::path::Path) {}
    pub fn counts_the_whole_day() -> bool {
        false
    }
}

#[cfg(windows)]
mod window {
    use std::path::Path;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            System::{
                LibraryLoader::GetModuleHandleW,
                Registry::{
                    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW,
                },
            },
            UI::{
                HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
                WindowsAndMessaging::{
                    FindWindowW, ICON_BIG, ICON_SMALL, IMAGE_ICON, IsIconic, LR_SHARED, LoadImageW,
                    MB_ICONERROR, MB_OK, MessageBoxW, SM_CXICON, SM_CXSMICON, SW_RESTORE,
                    SendMessageW, SetForegroundWindow, ShowWindow, WM_SETICON,
                },
            },
        },
        core::{HSTRING, PCWSTR, w},
    };

    /// The class of GPUI's windows. The setup looks for the same.
    const CLASS: PCWSTR = w!("GPUI::Window");
    /// Where the setup lists the app for Windows' Installed apps.
    const LISTED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Stremio Zen");

    /// Brings the other copy's window to the front, if it has one.
    pub fn show_other() -> bool {
        // SAFETY: plain calls on a window that may be gone by then, which they say.
        unsafe {
            let Ok(other) = FindWindowW(CLASS, &HSTRING::from(super::NAME)) else {
                return false;
            };
            if IsIconic(other).as_bool() {
                let _ = ShowWindow(other, SW_RESTORE);
            }
            let _ = SetForegroundWindow(other);
        }
        true
    }

    pub fn tell(why: &str) {
        let (why, name) = (HSTRING::from(why), HSTRING::from(super::NAME));
        // SAFETY: both texts outlive the call.
        unsafe { MessageBoxW(None, &why, &name, MB_OK | MB_ICONERROR) };
    }

    /// GPUI gives its windows the 32 pixel icon alone, which a taskbar on a scaled screen blurs.
    pub fn wear_icon(window: &gpui::Window) {
        let Ok(RawWindowHandle::Win32(handle)) =
            HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
        else {
            return;
        };
        let window = HWND(handle.hwnd.get() as *mut _);
        // SAFETY: the window is alive while its handle is borrowed; the icon is shared, so it's
        // the system's to free.
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else {
                return;
            };
            let dpi = GetDpiForWindow(window);
            for (which, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
                let size = GetSystemMetricsForDpi(metric, dpi);
                let id = PCWSTR(1 as _);
                if let Ok(icon) =
                    LoadImageW(Some(module.into()), id, IMAGE_ICON, size, size, LR_SHARED)
                {
                    let (which, icon) = (WPARAM(which as usize), LPARAM(icon.0 as isize));
                    SendMessageW(window, WM_SETICON, Some(which), Some(icon));
                }
            }
        }
    }

    /// A text in the user's own part of the registry.
    fn read(key: PCWSTR, name: PCWSTR) -> Option<String> {
        let mut text = [0u16; 512];
        let mut size = size_of_val(&text) as u32;
        // SAFETY: `size` is what `text` has room for; both live through the call.
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key,
                name,
                RRF_RT_REG_SZ,
                None,
                Some(text.as_mut_ptr().cast()),
                Some(&raw mut size),
            )
        };
        let end = text.iter().position(|c| *c == 0)?;
        read.is_ok().then(|| String::from_utf16_lossy(&text[..end]))
    }

    /// Whether the clock goes to 24, and not to 12 twice.
    pub fn counts_the_whole_day() -> bool {
        read(w!(r"Control Panel\International"), w!("iTime")).as_deref() == Some("1")
    }

    /// Has Windows' Installed apps say this version, if `exe` is the installed copy: updating from
    /// source puts a new one in its place without the setup.
    pub fn installed_version(exe: &Path) {
        let Some(folder) = exe.parent() else { return };
        let installed = read(LISTED, w!("InstallLocation"));
        if installed.is_none_or(|installed| Path::new(&installed) != folder) {
            return;
        }
        let version: Vec<u16> = concat!(env!("CARGO_PKG_VERSION"), "\0")
            .encode_utf16()
            .collect();
        // SAFETY: the length is the text's own, in bytes, with its end.
        let _ = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                LISTED,
                w!("DisplayVersion"),
                REG_SZ.0,
                Some(version.as_ptr().cast()),
                size_of_val(&version[..]) as u32,
            )
        };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_second_copy_waits_until_the_first_has_gone() {
        let folder = tempfile::tempdir().unwrap();
        let first = std::fs::File::create(folder.path().join("running")).unwrap();
        first.lock().unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(first);
        });
        assert!(super::is_alone(folder.path()));
        super::let_go();
        assert!(super::is_alone(folder.path()));
        super::let_go();
    }
}
