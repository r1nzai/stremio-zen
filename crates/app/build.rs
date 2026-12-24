//! Puts the commit this is built from into the app, which compares it with GitHub (`update.rs`),
//! and into its Windows file its icon and what it is.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        resources();
    }
    let git = |args: &[&str]| {
        let out = Command::new("git").args(args).output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        out.status.success().then(|| text.trim().to_owned())
    };
    // Empty outside a git checkout: there's nothing to compare with then.
    let commit = git(&["rev-parse", "HEAD"]).unwrap_or_default();
    println!("cargo:rustc-env=STREMIO_ZEN_COMMIT={commit}");
    println!("cargo:rerun-if-changed=build.rs");
    // A commit moves the branch's file; a switch, HEAD itself; a fetch can pack them both.
    let mut watched = vec!["HEAD".to_owned(), "packed-refs".to_owned()];
    watched.extend(git(&["symbolic-ref", "-q", "HEAD"]));
    for name in watched {
        if let Some(file) = git(&["rev-parse", "--git-path", &name])
            && Path::new(&file).exists()
        {
            println!("cargo:rerun-if-changed={file}");
        }
    }
}

/// GPUI takes icon 1 for its windows, and Windows the first there is for the file. The manifest is
/// GPUI's own.
fn resources() {
    const ICON: &str = "assets/icon/stremio-zen.ico";
    println!("cargo:rerun-if-changed={ICON}");
    let version = env!("CARGO_PKG_VERSION");
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join(ICON);
    let icon = icon.display().to_string().replace('\\', "/");
    let text = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "r1nzai"
      VALUE "FileDescription", "Stremio Zen"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "stremio-zen"
      VALUE "OriginalFilename", "stremio-zen.exe"
      VALUE "ProductName", "Stremio Zen"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#,
        numbers = version.replace('.', ","),
    );
    let file = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets it")).join("app.rc");
    fs::write(&file, text).expect("OUT_DIR can be written to");
    embed_resource::compile(&file, embed_resource::NONE)
        .manifest_required()
        .expect("Windows' resource compiler");
}
