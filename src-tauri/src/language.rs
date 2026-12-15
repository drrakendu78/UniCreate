/// Languages of the interface. Same list as `AppLanguage` in `src/lib/types.ts`.
pub const LANGUAGES: [&str; 5] = ["en", "fr", "ja", "zh-Hans", "zh-Hant"];

/// Language the interface starts in when none was chosen in the settings: the first of the
/// display languages of the operating system that the interface has, else English.
#[tauri::command]
pub fn system_language() -> &'static str {
    first_supported(sys_locale::get_locales())
}

/// Chromium's name for the language, for its own interface such as the context menu. None when its
/// file is not next to the app: Chromium then keeps its English texts.
pub fn chromium_locale() -> Option<&'static str> {
    let locale = chromium_name(system_language());
    let file = std::env::current_exe().ok()?.parent()?.join("locales").join(format!("{locale}.pak"));
    file.is_file().then_some(locale)
}

/// The files are chosen in `build.rs`.
fn chromium_name(language: &str) -> &'static str {
    match language {
        "fr" => "fr",
        "ja" => "ja",
        "zh-Hans" => "zh-CN",
        "zh-Hant" => "zh-TW",
        _ => "en-US",
    }
}

fn first_supported(preferred: impl Iterator<Item = String>) -> &'static str {
    preferred.into_iter().find_map(|tag| supported(&tag)).unwrap_or("en")
}

/// Interface language for a tag such as `ja-JP`, `zh-Hant-TW` or `fr_CA`.
fn supported(tag: &str) -> Option<&'static str> {
    let tag = tag.to_ascii_lowercase().replace('_', "-");
    let mut parts = tag.split('-');
    let language = parts.next()?;
    if language == "zh" {
        // Without a script, the region tells which one is used there.
        let traditional = parts.any(|part| ["hant", "tw", "hk", "mo"].contains(&part))
            && !tag.contains("hans");
        return Some(if traditional { "zh-Hant" } else { "zh-Hans" });
    }
    LANGUAGES.into_iter().find(|supported| *supported == language)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn language(preferred: &[&str]) -> &'static str {
        first_supported(preferred.iter().map(|tag| tag.to_string()))
    }

    #[test]
    fn follows_the_system_language() {
        assert_eq!(language(&["ja-JP", "ja", "en-US", "en"]), "ja");
        assert_eq!(language(&["ja"]), "ja");
        assert_eq!(language(&["fr-CA"]), "fr");
        assert_eq!(language(&["en-GB", "ja-JP"]), "en");
    }

    #[test]
    fn chinese_script_comes_from_the_tag_or_the_region() {
        for tag in ["zh-TW", "zh-HK", "zh-MO", "zh-Hant", "zh-Hant-TW", "zh_TW"] {
            assert_eq!(language(&[tag]), "zh-Hant", "{tag}");
        }
        for tag in ["zh", "zh-CN", "zh-SG", "zh-Hans", "zh-Hans-HK"] {
            assert_eq!(language(&[tag]), "zh-Hans", "{tag}");
        }
    }

    #[test]
    fn chromium_has_a_file_for_every_language() {
        for language in LANGUAGES {
            let name = chromium_name(language);
            assert_eq!(supported(name), Some(language), "{name}");
            let file = format!("cef-locales/{name}.pak");
            assert!(language == "en" || std::path::Path::new(&file).is_file(), "{file}");
        }
    }

    #[test]
    fn uses_the_next_preferred_language_then_english() {
        assert_eq!(language(&["de-DE", "ja-JP"]), "ja");
        assert_eq!(language(&["de-DE"]), "en");
        assert_eq!(language(&[]), "en");
        // Languages whose code starts like a supported one.
        assert_eq!(language(&["fry-NL", "jav-ID"]), "en");
    }
}
