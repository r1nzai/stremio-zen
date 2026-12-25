//! Stremio's links, `stremio:` ones, which a browser gives to whatever Windows says opens them.
//! That's this app only once it was asked for in Settings, and it can be taken back there. The
//! uninstaller knows the same keys.

use std::path::Path;

/// Who opens them on this PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    Us,
    /// Windows lists this app for them, and another one still opens them.
    Another,
    /// This app was never asked to, or gave them back.
    NotUs,
}

/// How this copy is started with a link.
fn command(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

pub fn opens(exe: &Path) -> Opens {
    decide(&command(exe), registry::now())
}

/// What Windows has of it.
#[derive(Debug, Default, PartialEq)]
struct Now {
    /// The command that's ours, from the copy that asked.
    ours: Option<String>,
    /// The command of whoever has the links as long as nobody was picked.
    plain: Option<String>,
    /// Who was picked in Windows' own settings, by the name of its entry.
    picked: Option<String>,
}

fn decide(command: &str, now: Now) -> Opens {
    if now.ours.as_deref() != Some(command) {
        return Opens::NotUs;
    }
    let us = match (now.picked, now.plain) {
        (Some(picked), _) => picked == OURS,
        (None, plain) => plain.as_deref() == Some(command),
    };
    if us { Opens::Us } else { Opens::Another }
}

/// Our entry's name.
const OURS: &str = "StremioZen.Link";

/// Lists this app as one that opens them, and has it open them if no other app does.
pub fn take(exe: &Path) -> Result<(), String> {
    registry::take(exe, &command(exe))
}

/// Takes away all of that, and nothing that's another app's.
pub fn give_back(exe: &Path) -> Result<(), String> {
    registry::give_back(&command(exe))
}

/// Windows' own page where it's picked which app opens what.
pub const PICK: &str = "ms-settings:defaultapps?registeredAppUser=Stremio%20Zen";

#[cfg(not(windows))]
mod registry {
    use std::path::Path;

    const NOT_HERE: &str = "This is only done on Windows.";

    pub fn now() -> super::Now {
        super::Now::default()
    }

    pub fn take(_: &Path, _: &str) -> Result<(), String> {
        Err(NOT_HERE.into())
    }

    pub fn give_back(_: &str) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
}

#[cfg(windows)]
mod registry {
    use std::path::Path;

    use windows::{
        Win32::{
            Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR},
            System::Registry::{
                HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW,
                RegSetKeyValueW,
            },
            UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
        },
        core::HSTRING,
    };

    use super::{Now, OURS};
    use crate::desktop::{NAME, read_registry};

    const PLAIN: &str = r"Software\Classes\stremio";
    /// What Windows' settings know this app by.
    const KNOWN: &str = r"Software\Stremio Zen";
    const LISTED: &str = r"Software\RegisteredApplications";
    const PICKED: &str =
        r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\stremio\UserChoice";
    const RUNS: &str = r"shell\open\command";

    fn ours() -> String {
        format!(r"Software\Classes\{OURS}")
    }

    pub fn now() -> Now {
        Now {
            ours: read_registry(HKEY_CURRENT_USER, &format!(r"{}\{RUNS}", ours()), ""),
            // The user's own goes before the PC's.
            plain: read_registry(HKEY_CURRENT_USER, &format!(r"{PLAIN}\{RUNS}"), "")
                .or_else(|| read_registry(HKEY_CLASSES_ROOT, &format!(r"stremio\{RUNS}"), "")),
            picked: read_registry(HKEY_CURRENT_USER, PICKED, "ProgId"),
        }
    }

    fn done(result: WIN32_ERROR) -> Result<(), String> {
        match result.ok() {
            Err(_) if result == ERROR_FILE_NOT_FOUND => Ok(()),
            result => result.map_err(|error| format!("Windows didn't allow it: {error}")),
        }
    }

    fn write(key: &str, name: &str, text: &str) -> Result<(), String> {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: the length is the text's own, in bytes, with its end.
        done(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(key),
                &HSTRING::from(name),
                REG_SZ.0,
                Some(units.as_ptr().cast()),
                size_of_val(&units[..]) as u32,
            )
        })
    }

    fn remove(key: &str) -> Result<(), String> {
        // SAFETY: a plain call on the user's own part.
        done(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) })
    }

    fn entry(key: &str, exe: &Path, command: &str) -> Result<(), String> {
        write(key, "", "URL:Stremio link")?;
        write(key, "URL Protocol", "")?;
        let icon = format!("\"{}\",0", exe.display());
        write(&format!(r"{key}\DefaultIcon"), "", &icon)?;
        write(&format!(r"{key}\{RUNS}"), "", command)
    }

    pub fn take(exe: &Path, command: &str) -> Result<(), String> {
        entry(&ours(), exe, command)?;
        let can = format!(r"{KNOWN}\Capabilities");
        write(&can, "ApplicationName", NAME)?;
        let says = "Your films and series, from the addons in your Stremio account.";
        write(&can, "ApplicationDescription", says)?;
        write(&format!(r"{can}\URLAssociations"), "stremio", OURS)?;
        write(LISTED, NAME, &can)?;
        // Another app's stays as it is: Windows asks, or is told in its settings.
        if now().plain.is_none_or(|plain| plain == command) {
            entry(PLAIN, exe, command)?;
        }
        tell();
        Ok(())
    }

    pub fn give_back(command: &str) -> Result<(), String> {
        let plain = format!(r"{PLAIN}\{RUNS}");
        if read_registry(HKEY_CURRENT_USER, &plain, "").as_deref() == Some(command) {
            remove(PLAIN)?;
        }
        // SAFETY: as in `remove`.
        done(unsafe {
            RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(LISTED),
                &HSTRING::from(NAME),
            )
        })?;
        remove(KNOWN)?;
        remove(&ours())?;
        tell();
        Ok(())
    }

    /// Browsers and Explorer look again.
    fn tell() {
        // SAFETY: this news comes with nothing.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_links_are_ours_only_if_windows_says_so() {
        let now = |ours: Option<&str>, plain: Option<&str>, picked: Option<&str>| {
            let own = |text: Option<&str>| text.map(Into::into);
            let now = Now {
                ours: own(ours),
                plain: own(plain),
                picked: own(picked),
            };
            decide("us", now)
        };
        assert_eq!(now(None, None, None), Opens::NotUs);
        assert_eq!(now(None, Some("them"), None), Opens::NotUs);
        assert_eq!(now(Some("us"), Some("us"), None), Opens::Us);
        assert_eq!(now(Some("us"), Some("them"), None), Opens::Another);
        assert_eq!(now(Some("us"), Some("them"), Some(OURS)), Opens::Us);
        assert_eq!(now(Some("us"), Some("us"), Some("Them")), Opens::Another);
        // Another copy asked, from another folder.
        assert_eq!(now(Some("older"), Some("older"), None), Opens::NotUs);
    }
}
