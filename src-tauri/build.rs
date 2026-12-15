use std::path::{Path, PathBuf};

/// Chromium's names for the languages of the interface, see `chromium_locale` in `src/language.rs`.
/// Tauri adds the English file itself.
#[cfg(windows)]
const LOCALES: [&str; 4] = ["fr", "ja", "zh-CN", "zh-TW"];

/// Copies the texts of Chromium's own interface, such as its context menu, to where
/// `bundle.resources` in `tauri.conf.json` takes them from.
#[cfg(windows)]
fn copy_chromium_locales() -> std::io::Result<()> {
    // Set by the build script of cef-dll-sys.
    let cef = PathBuf::from(std::env::var("DEP_CEF_DLL_WRAPPER_CEF_DIR").expect("cef-dll-sys names the CEF folder"));
    let target = Path::new("cef-locales");
    std::fs::create_dir_all(target)?;
    for locale in LOCALES {
        // The others hold the texts that differ by grammatical gender.
        for variant in ["", "_FEMININE", "_MASCULINE", "_NEUTER"] {
            let name = format!("{locale}{variant}.pak");
            let (from, to) = (cef.join("locales").join(&name), target.join(&name));
            let content = std::fs::read(from)?;
            // Writing it again would make cargo build the app again.
            if std::fs::read(&to).ok().as_ref() != Some(&content) {
                std::fs::write(to, content)?;
            }
        }
    }
    Ok(())
}

fn main() {
    #[cfg(windows)]
    copy_chromium_locales().expect("cannot copy the language files of Chromium");
    tauri_build::build()
}