//! Fills in and checks the manifest being edited.

use serde::Serialize;

use crate::github::{ExistingManifest, RepoMetadata};
use crate::installer_entry::find_duplicates;
use crate::yaml_generator::{LocaleData, ManifestData};

fn is_blank(value: &Option<String>) -> bool {
    value.as_deref().unwrap_or_default().is_empty()
}

fn present(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|v| !v.is_empty())
}

fn fill(field: &mut String, value: Option<&str>) {
    if field.is_empty() {
        *field = value.unwrap_or_default().to_string();
    }
}

fn fill_optional(field: &mut Option<String>, value: Option<&str>) {
    if is_blank(field) {
        *field = value.filter(|v| !v.is_empty()).map(str::to_string);
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Personal package names: `owner/repo:PackageIdentifier:Package Name`, comma-separated.
/// See `.env.example`.
fn find_mapping<'a>(mappings: &'a str, repo: &str) -> Option<(&'a str, &'a str)> {
    mappings.split(',').rev().find_map(|entry| {
        let mut parts = entry.trim().splitn(3, ':');
        let (key, id, name) = (parts.next()?, parts.next()?, parts.next()?);
        key.eq_ignore_ascii_case(repo).then_some((id, name))
    })
}

/// Completes the manifest with what GitHub says about the repository. What the user already
/// entered stays, except the release details when updating: those belong to the new version.
pub fn apply_repo_metadata(
    manifest: &mut ManifestData,
    meta: &RepoMetadata,
    is_update: bool,
    mappings: &str,
) {
    let locale = &mut manifest.locale;
    if is_update {
        if let Some(version) = present(&meta.version) {
            manifest.package_version = version.to_string();
        }
        for (field, value) in [
            (&mut locale.release_notes, &meta.release_notes),
            (&mut locale.release_notes_url, &meta.release_url),
            (&mut locale.release_date, &meta.release_date),
        ] {
            if let Some(value) = present(value) {
                *field = Some(value.to_string());
            }
        }
        return;
    }

    let owner = capitalize(&meta.owner);
    let repo_name = capitalize(&meta.repo_name);
    let mapping = find_mapping(mappings, &format!("{}/{}", meta.owner, meta.repo_name));
    let default_id = format!("{owner}.{repo_name}");
    let package_id = mapping.map(|(id, _)| id).filter(|id| !id.is_empty()).unwrap_or(&default_id);
    let package_name = mapping.map(|(_, name)| name).filter(|n| !n.is_empty()).unwrap_or(&repo_name);

    fill(&mut manifest.package_identifier, Some(package_id));
    fill(&mut manifest.package_version, meta.version.as_deref());

    fill(&mut locale.publisher, Some(&owner));
    fill(&mut locale.package_name, Some(package_name));
    fill(&mut locale.short_description, meta.description.as_deref());
    fill(&mut locale.license, meta.license.as_deref());
    fill_optional(&mut locale.description, meta.description.as_deref());
    fill_optional(&mut locale.package_url, present(&meta.homepage).or(Some(&meta.html_url)));
    fill_optional(&mut locale.publisher_url, Some(&format!("https://github.com/{}", meta.owner)));
    fill_optional(&mut locale.release_notes, meta.release_notes.as_deref());
    fill_optional(&mut locale.release_notes_url, meta.release_url.as_deref());
    fill_optional(&mut locale.release_date, meta.release_date.as_deref());
    if locale.tags.as_ref().is_none_or(Vec::is_empty) {
        locale.tags = Some(meta.topics.clone()).filter(|topics| !topics.is_empty());
    }
}

/// Starts the manifest of a new version from the published one.
pub fn manifest_for_update(existing: ExistingManifest) -> ManifestData {
    let mut additional_locales = existing.additional_locales;
    for locale in &mut additional_locales {
        // As for the default locale below.
        locale.release_notes = None;
        locale.release_notes_url = None;
        locale.release_date = None;
    }
    ManifestData {
        package_identifier: existing.package_identifier,
        package_version: String::new(),
        default_locale: existing.package_locale.clone(),
        minimum_os_version: existing.minimum_os_version,
        installer_defaults: existing.installer_defaults,
        installers: Vec::new(),
        locale: LocaleData {
            package_locale: existing.package_locale,
            publisher: existing.publisher,
            publisher_url: existing.publisher_url,
            publisher_support_url: existing.publisher_support_url,
            privacy_url: existing.privacy_url,
            author: existing.author,
            package_name: existing.package_name,
            package_url: existing.package_url,
            license: existing.license,
            license_url: existing.license_url,
            copyright: existing.copyright,
            copyright_url: existing.copyright_url,
            short_description: existing.short_description,
            description: existing.description,
            moniker: existing.moniker,
            tags: Some(existing.tags).filter(|tags| !tags.is_empty()),
            // Release details describe the published version, not the new one.
            release_notes: None,
            release_notes_url: None,
            release_date: None,
            carried_fields: existing.carried_fields,
        },
        additional_locales: Some(additional_locales).filter(|l| !l.is_empty()),
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestCheck {
    pub package_id_valid: bool,
    /// Everything the metadata step asks for is filled in and within the limits.
    pub metadata_complete: bool,
    /// For each installer, whether another one has the same architecture, type and scope.
    pub duplicate_installers: Vec<bool>,
}

fn is_package_id(id: &str) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id.chars().all(allowed)
        && id.char_indices().any(|(at, c)| c == '.' && at > 0 && at + 1 < id.len())
}

pub fn check_manifest(manifest: &ManifestData) -> ManifestCheck {
    // Counted like the counters next to the fields, in UTF-16 units.
    let fits = |text: &str, max: usize| text.encode_utf16().count() <= max;
    let required = |text: &str, max: usize| !text.trim().is_empty() && fits(text, max);
    let optional = |text: &Option<String>, max: usize| fits(text.as_deref().unwrap_or_default(), max);

    let locale = &manifest.locale;
    let tags = locale.tags.as_deref().unwrap_or_default();
    let package_id_valid = is_package_id(&manifest.package_identifier);
    ManifestCheck {
        package_id_valid,
        metadata_complete: package_id_valid
            && !manifest.package_version.trim().is_empty()
            && required(&locale.publisher, 256)
            && required(&locale.package_name, 256)
            && required(&locale.license, 512)
            && required(&locale.short_description, 256)
            && optional(&locale.description, 10000)
            && optional(&locale.author, 256)
            && optional(&locale.moniker, 40)
            && tags.len() <= 16
            && tags.iter().all(|tag| fits(tag, 40)),
        duplicate_installers: find_duplicates(&manifest.installers),
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct GitHubRepoName {
    pub owner: String,
    pub repo: String,
}

/// The GitHub repository a package's links point to. The license and release notes links are
/// the most reliable ones.
pub fn find_github_repo(locale: &LocaleData) -> Option<GitHubRepoName> {
    [
        &locale.license_url,
        &locale.release_notes_url,
        &locale.package_url,
        &locale.publisher_url,
        &locale.publisher_support_url,
        &locale.privacy_url,
        &locale.copyright_url,
    ]
    .into_iter()
    .flatten()
    .find_map(|url| {
        let host = url.to_ascii_lowercase().find("github.com/")?;
        let path = url[host + "github.com/".len()..].split(['?', '#']).next()?;
        let mut parts = path.split('/');
        let (owner, repo) = (parts.next()?.trim(), parts.next()?.trim());
        let lower = repo.to_ascii_lowercase();
        if owner.is_empty() || repo.is_empty() || lower.starts_with("releases") || lower.starts_with("blob") {
            return None;
        }
        let repo = if lower.ends_with(".git") { &repo[..repo.len() - 4] } else { repo };
        Some(GitHubRepoName { owner: owner.to_string(), repo: repo.to_string() })
    })
}

/// `Publisher.Package` from a link to a package folder in winget-pkgs.
pub fn parse_winget_pkgs_url(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?.trim();
    let parts: Vec<&str> = path.split('/').collect();
    let at = parts.iter().position(|part| part.ends_with("winget-pkgs"))?;
    match parts.get(at + 1..at + 7)? {
        [kind, branch, "manifests", letter, publisher, package]
            if matches!(*kind, "tree" | "blob")
                && !branch.is_empty()
                && letter.chars().count() == 1
                && !publisher.is_empty()
                && !package.is_empty() =>
        {
            Some(format!("{publisher}.{package}"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> ManifestData {
        serde_json::from_str(
            r#"{"packageIdentifier":"","packageVersion":"","defaultLocale":"en-US","installers":[],
                "locale":{"packageLocale":"en-US","publisher":"","packageName":"","license":"","shortDescription":""}}"#,
        )
        .unwrap()
    }

    fn repo() -> RepoMetadata {
        RepoMetadata {
            owner: "someone".into(),
            repo_name: "tool".into(),
            description: Some("A tool".into()),
            license: Some("MIT".into()),
            homepage: Some(String::new()),
            html_url: "https://github.com/someone/tool".into(),
            topics: vec!["cli".into()],
            version: Some("2.0".into()),
            release_notes: Some("New".into()),
            release_url: Some("https://github.com/someone/tool/releases/tag/v2.0".into()),
            release_date: Some("2026-01-02".into()),
        }
    }

    #[test]
    fn a_new_package_is_completed_without_overwriting() {
        let mut m = manifest();
        m.locale.license = "Apache-2.0".into();
        apply_repo_metadata(&mut m, &repo(), false, "");
        assert_eq!(m.package_identifier, "Someone.Tool");
        assert_eq!(m.package_version, "2.0");
        assert_eq!(m.locale.license, "Apache-2.0");
        assert_eq!(m.locale.package_url.as_deref(), Some("https://github.com/someone/tool"));
        assert_eq!(m.locale.publisher_url.as_deref(), Some("https://github.com/someone"));
        assert_eq!(m.locale.tags.as_deref(), Some(&["cli".to_string()][..]));
        assert!(check_manifest(&m).metadata_complete);
    }

    #[test]
    fn personal_mappings_name_the_package() {
        let mut m = manifest();
        apply_repo_metadata(&mut m, &repo(), false, "a/b:A.B:C, Someone/Tool:My.App:My App: Pro");
        assert_eq!((m.package_identifier.as_str(), m.locale.package_name.as_str()), ("My.App", "My App: Pro"));
    }

    #[test]
    fn an_update_only_takes_the_release_details() {
        let mut m = manifest();
        m.package_identifier = "Other.Name".into();
        m.locale.release_notes = Some("Old".into());
        apply_repo_metadata(&mut m, &repo(), true, "");
        assert_eq!((m.package_identifier.as_str(), m.package_version.as_str()), ("Other.Name", "2.0"));
        assert_eq!(m.locale.release_notes.as_deref(), Some("New"));
        assert_eq!((m.locale.publisher.as_str(), m.locale.description), ("", None));
    }

    #[test]
    fn package_identifiers() {
        for id in ["A.B", "Mozilla.Firefox", "7zip.7zip", "a-b_c.d.e", "a..b"] {
            assert!(is_package_id(id), "{id}");
        }
        for id in ["", "A", "A.", ".B", "-a.b", "A B.C", "Ä.B", "A.B/c"] {
            assert!(!is_package_id(id), "{id}");
        }
    }

    #[test]
    fn limits_are_checked() {
        let mut m = manifest();
        apply_repo_metadata(&mut m, &repo(), false, "");
        m.locale.moniker = Some("x".repeat(41));
        assert!(!check_manifest(&m).metadata_complete);
        m.locale.moniker = None;
        m.locale.license = "  ".into();
        assert!(!check_manifest(&m).metadata_complete);
    }

    #[test]
    fn repositories_are_found_in_links() {
        let mut locale = manifest().locale;
        assert_eq!(find_github_repo(&locale), None);
        locale.publisher_url = Some("https://github.com/onlyowner".into());
        assert_eq!(find_github_repo(&locale), None);
        locale.package_url = Some("https://GitHub.com/Some/Repo.git?x=1".into());
        assert_eq!(find_github_repo(&locale), Some(GitHubRepoName { owner: "Some".into(), repo: "Repo".into() }));
        locale.license_url = Some("https://github.com/a/b/blob/main/LICENSE".into());
        assert_eq!(find_github_repo(&locale).unwrap().repo, "b");
    }

    #[test]
    fn winget_pkgs_links() {
        let base = "https://github.com/microsoft/winget-pkgs";
        let id = |path: &str| parse_winget_pkgs_url(&format!("{base}{path}"));
        assert_eq!(id("/tree/master/manifests/m/Mozilla/Firefox").as_deref(), Some("Mozilla.Firefox"));
        assert_eq!(id("/blob/master/manifests/m/Mozilla/Firefox/1.0/x.yaml").as_deref(), Some("Mozilla.Firefox"));
        assert_eq!(id("/tree/master/manifests/m/Mozilla"), None);
        assert_eq!(id("/pull/1"), None);
    }
}
