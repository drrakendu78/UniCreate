//! Download URLs that always lead to the latest version, such as
//! `github.com/owner/repo/releases/latest/download/setup.exe`.
//!
//! A manifest holds the hash of one file, so winget refuses to install from such a URL as soon
//! as a new version is out. Most of them redirect to the URL of the version: that one is
//! written to the manifest. The others are checked again right before the submission.

use reqwest::Url;
use serde::Deserialize;

use crate::yaml_generator::{InstallerEntry, YamlFile};

/// The URL to write to the manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct InstallerUrl {
    pub url: String,
    /// The URL the user entered, when `url` is the one of the version it led to.
    pub original: Option<String>,
    /// Another file may be behind `url` later on.
    pub may_change: bool,
}

impl InstallerUrl {
    pub fn unresolved(url: &str) -> Self {
        Self { url: url.to_string(), original: None, may_change: may_change(url) }
    }

    /// `redirects` are the URLs that `url` led to, in order.
    pub fn resolve(url: &str, redirects: &[Url]) -> Self {
        let entered = Self::unresolved(url);
        if !entered.may_change {
            return entered;
        }
        match redirects.iter().find_map(version_url) {
            Some(version) => Self { url: version, original: Some(url.to_string()), may_change: false },
            None => entered,
        }
    }

    pub fn apply_to(self, entry: &mut InstallerEntry) {
        entry.installer_url = self.url;
        entry.original_url = self.original;
        entry.url_may_change = self.may_change;
    }
}

/// The parts of a URL that say which file it is. The host is left out, and so are the owner and
/// the repository on GitHub: a name like `latest-app` says nothing.
struct UrlParts {
    /// Tag of a GitHub release download.
    tag: Option<String>,
    path: Vec<String>,
    query: String,
}

/// Without the escapes: `Setup%2064.exe` has no number 2064.
fn unescape(text: &str) -> String {
    let mut parts = text.split('%');
    let mut plain = parts.next().unwrap_or_default().to_string();
    for part in parts {
        plain.push(' ');
        plain.push_str(part.get(2..).unwrap_or_default());
    }
    plain
}

fn url_parts(url: &Url) -> UrlParts {
    let mut path: Vec<String> = url.path().split('/').filter(|s| !s.is_empty()).map(unescape).collect();
    let mut tag = None;
    if url.host_str() == Some("github.com") && path.len() > 2 {
        path.drain(..2);
        if path.len() > 3 && path[0] == "releases" && path[1] == "download" {
            // A tag may contain slashes.
            tag = Some(path[2..path.len() - 1].join("/"));
        }
    }
    UrlParts { tag, path, query: unescape(url.query().unwrap_or_default()) }
}

impl UrlParts {
    fn says_latest(&self) -> bool {
        self.path.iter().chain([&self.query]).any(|part| part.to_ascii_lowercase().contains("latest"))
    }

    /// A version number, a date or the hash of the file.
    fn names_version(&self) -> bool {
        self.tag.as_ref().is_some_and(|tag| tag.contains(|c: char| c.is_ascii_digit()))
            || self.path.iter().chain([&self.query]).any(|part| has_dotted_number(part))
            || self.path.iter().any(|part| is_long_id(part))
            || has_three_numbers(&self.path.join("/"))
    }

    /// `7z2409-x64.exe`: likely a version, but it could also be part of the name.
    fn file_has_long_number(&self) -> bool {
        self.path.last().is_some_and(|file| {
            file.split(|c: char| !c.is_ascii_digit())
                .any(|number| number.len() >= 3 && !matches!(number, "386" | "486" | "586" | "686"))
        })
    }
}

fn has_dotted_number(text: &str) -> bool {
    text.as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_digit() && w[1] == b'.' && w[2].is_ascii_digit())
}

/// `1_2_3`, `2026/01/15`
fn has_three_numbers(path: &str) -> bool {
    let is_number = |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    let words: Vec<&str> = path
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|word| word.strip_prefix(['v', 'V']).unwrap_or(word))
        .collect();
    words.windows(3).any(|three| three.iter().all(|word| is_number(word)))
}

/// A GUID or the hash of a file.
fn is_long_id(segment: &str) -> bool {
    let id = segment.replace('-', "");
    id.len() >= 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether the file behind `url` may be replaced by another one.
pub fn may_change(url: &str) -> bool {
    let Ok(url) = Url::parse(url) else {
        return false;
    };
    let parts = url_parts(&url);
    parts.says_latest() || !(parts.names_version() || parts.file_has_long_number())
}

/// `url` as it can be written to a manifest, when it is the one of a version. A query mostly
/// means that the link expires or is for one person.
fn version_url(url: &Url) -> Option<String> {
    let mut url = url.clone();
    url.set_fragment(None);
    // Works without the query too, and then picks a mirror each time.
    if url.host_str() == Some("downloads.sourceforge.net") && url.path().starts_with("/project/") {
        url.set_query(None);
    }
    let parts = url_parts(&url);
    (url.query().is_none() && !parts.says_latest() && parts.names_version()).then(|| url.to_string())
}

/// The architecture in the folders or the query of a URL, for a file whose name has none.
pub fn architecture(url: &Url) -> Option<&'static str> {
    let parts = url_parts(url);
    let text = format!("{}/{}", parts.path.join("/"), parts.query).to_ascii_lowercase().replace("x86_64", "x64");
    let has = |names: &[&str]| text.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| names.contains(&word));
    if has(&["arm64", "aarch64"]) {
        Some("arm64")
    } else if has(&["x64", "amd64", "win64"]) {
        Some("x64")
    } else if has(&["x86", "win32", "ia32", "i686", "i386"]) {
        Some("x86")
    } else {
        None
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct HashedUrl {
    pub installer_url: String,
    pub installer_sha256: String,
}

/// The installers in the manifest whose file may have been replaced since it was hashed.
pub fn urls_to_check(files: &[YamlFile]) -> Result<Vec<HashedUrl>, String> {
    #[derive(Deserialize)]
    struct InstallerManifest {
        #[serde(rename = "Installers")]
        installers: Vec<HashedUrl>,
    }
    let Some(file) = files.iter().find(|file| file.file_name.ends_with(".installer.yaml")) else {
        return Ok(Vec::new());
    };
    let manifest: InstallerManifest =
        serde_yaml::from_str(&file.content).map_err(|e| format!("Installer YAML parse error: {}", e))?;
    let mut urls: Vec<HashedUrl> = Vec::new();
    for installer in manifest.installers {
        // The same file is often listed once for the user and once for the machine.
        if may_change(&installer.installer_url) && !urls.contains(&installer) {
            urls.push(installer);
        }
    }
    Ok(urls)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(url: &str, redirects: &[&str]) -> InstallerUrl {
        let redirects: Vec<Url> = redirects.iter().map(|r| Url::parse(r).unwrap()).collect();
        InstallerUrl::resolve(url, &redirects)
    }

    #[test]
    fn urls_of_a_version_stay() {
        for url in [
            "https://github.com/o/latest-app/releases/download/v1.0/setup.exe",
            "https://github.com/o/r/releases/download/v5/setup.exe",
            "https://github.com/o/r/releases/download/nightly/setup-1.2.3.exe",
            "https://github.com/o/r/releases/download/@scope/app@2.6.11/setup.exe",
            "https://example.com/app/1.2/setup.exe",
            "https://example.com/app_1_2_3.exe",
            "https://example.com/2026/01/15/setup.exe",
            "https://example.com/get.php?version=3.4.5",
            "https://example.com/Firefox%20Setup%20162.0.1.exe",
            "https://www.7-zip.org/a/7z2409-x64.exe",
            "https://e.com/pr/ced55bd0-7b56-4221-832d-ba87f2f40e8c/setup.exe",
        ] {
            assert!(!may_change(url), "{url}");
            let expected = InstallerUrl { url: url.into(), original: None, may_change: false };
            assert_eq!(resolve(url, &["https://cdn.example.com/9.9/other.exe"]), expected);
        }
    }

    #[test]
    fn a_latest_url_becomes_the_one_of_the_version() {
        let signed = "https://release-assets.githubusercontent.com/a/52cb20d6-5f77-4123-9577-53a630d15116?se=2026-12-15&sig=x";
        for (url, redirects, version) in [
            (
                "https://github.com/jqlang/jq/releases/latest/download/jq-windows-amd64.exe",
                vec!["https://github.com/jqlang/jq/releases/download/jq-1.8.2/jq-windows-amd64.exe", signed],
                "https://github.com/jqlang/jq/releases/download/jq-1.8.2/jq-windows-amd64.exe",
            ),
            (
                "https://code.visualstudio.com/sha/download?build=stable&os=win32-x64-user",
                vec!["https://vscode.download.prss.microsoft.com/dbazure/download/stable/b0a88f1ae0e77a6c2f8c67a67ff4f514ab307a97/VSCodeUserSetup-x64-1.151.0.exe"],
                "https://vscode.download.prss.microsoft.com/dbazure/download/stable/b0a88f1ae0e77a6c2f8c67a67ff4f514ab307a97/VSCodeUserSetup-x64-1.151.0.exe",
            ),
            (
                "https://download.mozilla.org/?product=firefox-latest-ssl&os=win64&lang=en-US",
                vec!["https://download-installer.cdn.mozilla.net/pub/firefox/releases/162.0.1/win64/en-US/Firefox%20Setup%20162.0.1.exe"],
                "https://download-installer.cdn.mozilla.net/pub/firefox/releases/162.0.1/win64/en-US/Firefox%20Setup%20162.0.1.exe",
            ),
            (
                "https://aka.ms/vs/17/release/vc_redist.x64.exe",
                vec!["https://download.visualstudio.microsoft.com/download/pr/ced55bd0-7b56-4221-832d-ba87f2f40e8c/CC0FF0EB1DC3F5188AE6300FAEF32BF5BEEBA4BDD6E8E445A9184072096B713B/VC_redist.x64.exe"],
                "https://download.visualstudio.microsoft.com/download/pr/ced55bd0-7b56-4221-832d-ba87f2f40e8c/CC0FF0EB1DC3F5188AE6300FAEF32BF5BEEBA4BDD6E8E445A9184072096B713B/VC_redist.x64.exe",
            ),
            (
                "https://sourceforge.net/projects/sevenzip/files/latest/download",
                vec![
                    "https://downloads.sourceforge.net/project/sevenzip/7-Zip/26.06/7z2606-x64.exe?ts=gAAAA&use_mirror=m",
                    "https://m.dl.sourceforge.net/project/sevenzip/7-Zip/26.06/7z2606-x64.exe?viasf=1&e=1797430686",
                ],
                "https://downloads.sourceforge.net/project/sevenzip/7-Zip/26.06/7z2606-x64.exe",
            ),
        ] {
            let expected = InstallerUrl { url: version.into(), original: Some(url.into()), may_change: false };
            assert_eq!(resolve(url, &redirects), expected);
        }
    }

    #[test]
    fn other_latest_urls_are_marked() {
        for (url, redirects) in [
            ("https://dl.google.com/chrome/install/googlechromestandaloneenterprise64.msi", vec![]),
            ("https://nodejs.org/dist/latest/node-v25.1.0-x64.msi", vec![]),
            ("https://github.com/o/r/releases/download/nightly/setup-x64.exe", vec!["https://cdn.example.com/1.2/a?sig=x"]),
            ("https://github.com/o/r/releases/download/latest/setup-1.2.3.exe", vec![]),
            ("https://example.com/Setup%2064.exe", vec!["https://cdn.example.com/latest/1.2/setup.exe"]),
            // Maybe just the name of the program.
            ("https://example.com/setup", vec!["https://cdn.example.com/app365.exe"]),
        ] {
            let expected = InstallerUrl { url: url.into(), original: None, may_change: true };
            assert_eq!(resolve(url, &redirects), expected);
        }
    }

    #[test]
    fn architectures_in_urls() {
        for (url, expected) in [
            ("https://e.com/distro/stable/win/x64/1.0/Setup.exe", Some("x64")),
            ("https://e.com/sha/download?build=stable&os=win32-x64-user", Some("x64")),
            ("https://e.com/?os=win&arch=arm64", Some("arm64")),
            ("https://e.com/?os=win32", Some("x86")),
            ("https://x64.com/alarm/charm/Setup.exe", None),
        ] {
            assert_eq!(architecture(&Url::parse(url).unwrap()), expected, "{url}");
        }
    }

    #[test]
    fn only_urls_that_may_change_are_checked_again() {
        let yaml = |content: &str| {
            [YamlFile { file_name: "A.B.installer.yaml".into(), content: content.into() }]
        };
        let installer = |url: &str| format!("- Architecture: x64\n  InstallerUrl: {url}\n  InstallerSha256: AB12\n");
        let latest = "https://e.com/latest/setup.exe";
        let content = format!(
            "PackageVersion: 1.0\nInstallers:\n{}{}{}",
            installer(latest),
            installer("https://e.com/1.2/setup.exe"),
            installer(latest),
        );
        let expected = HashedUrl { installer_url: latest.into(), installer_sha256: "AB12".into() };
        assert_eq!(urls_to_check(&yaml(&content)), Ok(vec![expected]));
        assert!(urls_to_check(&yaml("Installers: [")).is_err());
        assert_eq!(urls_to_check(&[]), Ok(vec![]));
    }
}
