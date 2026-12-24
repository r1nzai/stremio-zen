//! The few functions of libmpv that are used, found when the app runs: building needs nothing of
//! mpv's, and without it everything but playing still works.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::PathBuf,
    sync::Arc,
};

use libloading::Library as Dynamic;

pub enum Handle {}

#[repr(C)]
pub struct RawEvent {
    pub id: c_int,
    pub error: c_int,
    pub reply: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct RawProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct RawEndFile {
    pub reason: c_int,
    pub error: c_int,
    // More follows, which isn't read.
}

#[repr(C)]
pub struct RawLog {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

pub mod event {
    pub const SHUTDOWN: i32 = 1;
    pub const LOG_MESSAGE: i32 = 2;
    pub const COMMAND_REPLY: i32 = 5;
    pub const START_FILE: i32 = 6;
    pub const END_FILE: i32 = 7;
    pub const PLAYBACK_RESTART: i32 = 21;
    pub const PROPERTY_CHANGE: i32 = 22;
}

pub mod end {
    pub const STOPPED: i32 = 2;
    pub const FAILED: i32 = 4;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Format {
    String = 1,
    Flag = 3,
    Int = 4,
    Double = 5,
}

macro_rules! functions {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        pub struct Functions {
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
        }

        impl Functions {
            /// # Safety
            /// `library` must be libmpv, and must stay loaded for as long as these are called.
            unsafe fn find(library: &Dynamic) -> Result<Self, libloading::Error> {
                Ok(Self {
                    // SAFETY: the types are those of mpv/client.h, which only ever grows.
                    $($name: *unsafe {
                        library.get(concat!("mpv_", stringify!($name), "\0").as_bytes())?
                    },)*
                })
            }
        }
    };
}

functions! {
    client_api_version: fn() -> std::ffi::c_ulong;
    create: fn() -> *mut Handle;
    initialize: fn(*mut Handle) -> c_int;
    terminate_destroy: fn(*mut Handle);
    error_string: fn(c_int) -> *const c_char;
    set_option_string: fn(*mut Handle, *const c_char, *const c_char) -> c_int;
    command_async: fn(*mut Handle, u64, *mut *const c_char) -> c_int;
    request_log_messages: fn(*mut Handle, *const c_char) -> c_int;
    observe_property: fn(*mut Handle, u64, *const c_char, c_int) -> c_int;
    get_property: fn(*mut Handle, *const c_char, c_int, *mut c_void) -> c_int;
    unobserve_property: fn(*mut Handle, u64) -> c_int;
    wait_event: fn(*mut Handle, f64) -> *mut RawEvent;
}

/// libmpv, loaded.
#[derive(Clone)]
pub struct Library {
    pub(crate) functions: Arc<Functions>,
    /// Never unloaded: mpv leaves threads and callbacks of its own behind.
    _library: &'static Dynamic,
}

#[derive(Debug, thiserror::Error)]
#[error("mpv isn't here: {name} wasn't found")]
pub struct MissingLibrary {
    pub name: &'static str,
    pub looked_in: Vec<PathBuf>,
}

#[cfg(windows)]
const NAME: &str = "libmpv-2.dll";
#[cfg(target_os = "macos")]
const NAME: &str = "libmpv.2.dylib";
#[cfg(not(any(windows, target_os = "macos")))]
const NAME: &str = "libmpv.so.2";

impl Library {
    /// `STREMIO_ZEN_MPV` if it names one, else beside the app, else the copy an installed Stremio
    /// has (Windows), else wherever the system keeps it.
    pub fn load() -> Result<Self, MissingLibrary> {
        let mut looked_in: Vec<PathBuf> = std::env::var_os("STREMIO_ZEN_MPV")
            .map(PathBuf::from)
            .into_iter()
            .collect();
        looked_in.extend(
            std::env::current_exe()
                .ok()
                .and_then(|app| Some(app.parent()?.join(NAME))),
        );
        if cfg!(windows) {
            for (variable, below) in [
                ("LOCALAPPDATA", r"Programs\Stremio"),
                ("ProgramFiles", "Stremio"),
            ] {
                looked_in.extend(
                    std::env::var_os(variable)
                        .map(|folder| PathBuf::from(folder).join(below).join(NAME)),
                );
            }
        }
        for path in looked_in.iter().filter(|path| path.is_file()) {
            // SAFETY: loading runs the library's own start-up code; it's libmpv by its name.
            match unsafe { Dynamic::new(path) }.and_then(Self::from_dynamic) {
                Ok(library) => return Ok(library),
                Err(error) => tracing::warn!("{} doesn't load: {error}", path.display()),
            }
        }
        if !cfg!(windows) {
            // SAFETY: as above.
            if let Ok(library) = unsafe { Dynamic::new(NAME) }.and_then(Self::from_dynamic) {
                return Ok(library);
            }
        }
        Err(MissingLibrary {
            name: NAME,
            looked_in,
        })
    }

    fn from_dynamic(library: Dynamic) -> Result<Self, libloading::Error> {
        let library: &'static Dynamic = Box::leak(Box::new(library));
        // SAFETY: it's libmpv, and leaking it keeps it loaded.
        let functions = Arc::new(unsafe { Functions::find(library)? });
        // SAFETY: takes nothing and only returns a number.
        // A C long: as wide as this on Windows, and wider elsewhere.
        #[allow(clippy::unnecessary_cast)]
        let version = unsafe { (functions.client_api_version)() } as u32;
        tracing::info!("libmpv, client API {}.{}", version >> 16, version & 0xffff);
        Ok(Self {
            functions,
            _library: library,
        })
    }

    pub(crate) fn error(&self, code: c_int) -> String {
        // SAFETY: returns a static string for any number.
        unsafe { CStr::from_ptr((self.functions.error_string)(code)) }
            .to_string_lossy()
            .into_owned()
    }
}

/// For mpv; a NUL can't be in what it takes, so what's after one is left out.
pub fn c(text: &str) -> CString {
    CString::new(text.split('\0').next().unwrap_or_default()).expect("no NUL is left")
}
