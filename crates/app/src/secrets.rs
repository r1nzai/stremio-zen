//! What lets the app act for the user somewhere, kept so that only they can read it: on Windows
//! encrypted for their Windows account. Elsewhere, where the app is only developed, it's a file
//! that only its owner can read.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Where the secret `name` is of whoever `whose` is. What was kept before there were profiles
/// becomes theirs.
pub fn file(folder: &Path, name: &str, whose: &str) -> PathBuf {
    let own = folder.join(format!("{name}-{whose}.key"));
    if !own.exists() {
        let _ = fs::rename(folder.join(format!("{name}.key")), &own);
    }
    own
}

/// None takes it away.
pub fn keep(file: &Path, secret: Option<&[u8]>) -> io::Result<()> {
    let Some(secret) = secret else {
        return match fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    };
    // Beside it and then over it, once it's on the disk: a crash or a power cut leaves the old one
    // or the new one.
    let new = file.with_extension("new");
    write(&new, &guard::lock(secret)?)?;
    fs::rename(&new, file)
}

/// None if there's none, or it's another Windows account's.
pub fn read(file: &Path) -> Option<Vec<u8>> {
    guard::open(&fs::read(file).ok()?).ok()
}

#[cfg(unix)]
fn write(file: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = fs::remove_file(file);
    let options = &mut fs::OpenOptions::new();
    let mut file = options
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(not(unix))]
fn write(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(file)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(not(windows))]
mod guard {
    use std::io;

    pub fn lock(secret: &[u8]) -> io::Result<Vec<u8>> {
        Ok(secret.to_vec())
    }

    pub fn open(locked: &[u8]) -> io::Result<Vec<u8>> {
        Ok(locked.to_vec())
    }
}

#[cfg(windows)]
mod guard {
    use std::io;

    use windows::Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_ptr().cast_mut(),
        }
    }

    /// Copies what Windows made, and gives it back.
    fn take(made: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: Windows allocated so many bytes there, and leaves freeing them to us.
        unsafe {
            let bytes = std::slice::from_raw_parts(made.pbData, made.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(made.pbData.cast())));
            bytes
        }
    }

    pub fn lock(secret: &[u8]) -> io::Result<Vec<u8>> {
        let mut made = CRYPT_INTEGER_BLOB::default();
        // SAFETY: `secret` lives through the call, which only reads it.
        unsafe {
            CryptProtectData(
                &blob(secret),
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut made,
            )
        }?;
        Ok(take(made))
    }

    pub fn open(locked: &[u8]) -> io::Result<Vec<u8>> {
        let mut made = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as in `lock`.
        unsafe {
            CryptUnprotectData(
                &blob(locked),
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut made,
            )
        }?;
        Ok(take(made))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn gives_back_what_it_was_given() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("trakt.key");
        assert_eq!(super::read(&file), None);
        super::keep(&file, Some(b"one")).unwrap();
        super::keep(&file, Some(b"another")).unwrap();
        assert_eq!(super::read(&file).unwrap(), b"another");
        #[cfg(windows)]
        assert_ne!(std::fs::read(&file).unwrap(), b"another");
        super::keep(&file, None).unwrap();
        super::keep(&file, None).unwrap();
        assert_eq!(super::read(&file), None);
    }
}
