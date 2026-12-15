//! Finds the package that the user means: an identifier is taken as it is, a URL leads to one.

use crate::github::{self, GitHubContentItem, CONTENTS};

/// How many packages with a similar name are looked into for the URL of a repository.
const MAX_SIMILAR: usize = 10;

#[derive(Debug, PartialEq)]
enum Target {
    Id(String),
    /// Folder in winget-pkgs, below the letter. It may be the one of a version.
    Folder(Vec<String>),
    PullRequest(u64),
    Repo { owner: String, name: String },
    Unknown,
}

fn target(input: &str) -> Target {
    let input = input.trim().trim_matches(|c| "\"'<>".contains(c)).trim();
    let address = input.split(['?', '#']).next().unwrap_or("");
    let address = address.split_once("://").map_or(address, |(_, rest)| rest).replace("%2B", "+").replace("%2b", "+");
    if !input.contains('/') {
        return Target::Id(input.to_string());
    }
    let parts: Vec<&str> = address.split('/').filter(|part| !part.is_empty()).collect();

    // .../winget-pkgs/blob/<branch>/manifests/m/Mozilla/Firefox/1.0/Mozilla.Firefox.yaml
    let manifests = parts.windows(2).position(|pair| pair[0] == "manifests" && pair[1].chars().count() == 1);
    if let Some(at) = manifests {
        let folder = &parts[at + 2..];
        return match folder.last().and_then(|file| manifest_id(file)) {
            Some(id) => Target::Id(id),
            None if folder.len() >= 2 => Target::Folder(folder.iter().map(|part| part.to_string()).collect()),
            None => Target::Unknown,
        };
    }

    let host = parts.first().map(|host| host.to_ascii_lowercase()).unwrap_or_default();
    match (host.trim_start_matches("www."), parts.get(1..).unwrap_or_default()) {
        ("github.com", [_, name, "pull", number, ..]) if name.eq_ignore_ascii_case("winget-pkgs") => {
            number.parse().map_or(Target::Unknown, Target::PullRequest)
        }
        ("github.com", [_, name, ..]) if name.eq_ignore_ascii_case("winget-pkgs") => Target::Unknown,
        ("github.com" | "raw.githubusercontent.com", [owner, name, ..]) => Target::Repo {
            owner: owner.to_string(),
            name: name.strip_suffix(".git").unwrap_or(name).to_string(),
        },
        ("winstall.app", ["apps", id, ..]) => Target::Id(id.to_string()),
        ("winget.run", ["pkg", publisher, package, ..]) => Target::Id(format!("{publisher}.{package}")),
        _ => Target::Unknown,
    }
}

/// The package of a manifest file: `A.B.yaml`, `A.B.installer.yaml` or `A.B.locale.en-US.yaml`.
fn manifest_id(file: &str) -> Option<String> {
    let name = file.strip_suffix(".yaml")?;
    let name = name.strip_suffix(".installer").unwrap_or(name);
    let name = name.rsplit_once(".locale.").map_or(name, |(id, _)| id);
    name.contains('.').then(|| name.to_string())
}

/// Package and version from the title of a pull request, such as
/// `New version: BurntSushi.ripgrep.MSVC version 15.0.0`.
fn named_version(title: &str) -> Option<(&str, &str)> {
    let mut words = title.split_whitespace();
    let id = words.find(|word| word.contains('.') && word.contains(|c: char| c.is_alphabetic()) && !word.ends_with('.'))?;
    let version = words.skip_while(|word| !word.eq_ignore_ascii_case("version")).nth(1)?;
    Some((id, version))
}

/// Whether a manifest contains the URL of this repository, or of something in it.
fn mentions_repo(manifest: &str, owner: &str, name: &str) -> bool {
    let manifest = manifest.to_ascii_lowercase();
    let repo = format!("github.com/{owner}/{name}").to_ascii_lowercase();
    manifest.match_indices(&repo).any(|(at, _)| {
        let next = manifest[at + repo.len()..].chars().next();
        !next.is_some_and(|c| c.is_alphanumeric() || "-_.".contains(c))
    })
}

fn add_new(ids: &mut Vec<String>, id: String) {
    if !ids.iter().any(|known| known.eq_ignore_ascii_case(&id)) {
        ids.push(id);
    }
}

/// The folder of a package leads to its identifier, and the one of a version to the package.
async fn package_of_folder(folder: &[String], token: Option<&str>) -> Result<String, String> {
    if folder.len() == 2 {
        return Ok(folder.join("."));
    }
    let letter = folder[0].chars().next().unwrap_or('_').to_lowercase();
    // The folder of an old version may be gone: then the one above it tells.
    for depth in (3..=folder.len()).rev() {
        let url = format!("{CONTENTS}/{letter}/{}", folder[..depth].join("/"));
        if let Some(files) = github::get_optional::<Vec<GitHubContentItem>>(&url, token).await? {
            return Ok(files.iter().find_map(|file| manifest_id(&file.name)).unwrap_or_else(|| folder[..depth].join(".")));
        }
    }
    Ok(folder[..2].join("."))
}

async fn packages_of_pull_request(number: u64, token: Option<&str>) -> Result<Vec<String>, String> {
    let mut ids = Vec::new();
    for path in github::pull_request_files(number, token).await? {
        if let Target::Id(id) = target(&path) {
            add_new(&mut ids, id);
        }
    }
    Ok(ids)
}

/// The packages whose installers come from a repository. winget-pkgs cannot be searched for a URL
/// without signing in, but the titles of its pull requests name the packages: the ones that are
/// named like the repository are looked into.
async fn packages_of_repo(owner: &str, name: &str, token: Option<&str>) -> Result<Vec<String>, String> {
    let found = github::search_pull_requests(&format!("is:merged in:title \"{name}\""), 100, token).await;

    let mut similar: Vec<(&str, &str)> = Vec::new();
    for title in found.iter().flatten().map(|pr| pr.title.as_str()) {
        if let Some((id, version)) = named_version(title) {
            // The newest pull request of each package comes first.
            if !similar.iter().any(|(known, _)| known.eq_ignore_ascii_case(id)) {
                similar.push((id, version));
            }
        }
    }
    let owner_prefix = format!("{}.", owner.to_ascii_lowercase());
    similar.sort_by_key(|(id, _)| !id.to_ascii_lowercase().starts_with(&owner_prefix));

    let manifests = similar.into_iter().take(MAX_SIMILAR).map(|(id, version)| async move {
        github::validate_package_id(id).ok()?;
        github::validate_version(version).ok()?;
        let path = format!("{}/{version}/{id}.installer.yaml", github::package_path(id));
        let manifest = github::fetch_manifest(&path).await.ok()?;
        mentions_repo(&manifest, owner, name).then(|| id.to_string())
    });
    let mut ids = Vec::new();
    for id in futures_util::future::join_all(manifests).await.into_iter().flatten() {
        add_new(&mut ids, id);
    }
    if !ids.is_empty() {
        ids.sort_unstable();
        return Ok(ids);
    }

    // Many packages are simply named after their repository.
    let same_name = format!("{owner}.{name}");
    if github::validate_package_id(&same_name).is_ok() && github::check_package_exists(&same_name, token).await? {
        return Ok(vec![same_name]);
    }
    found.map(|_| ids)
}

/// The packages for an identifier or a URL. More than one: the user has to choose.
pub async fn find_packages(input: &str, token: Option<&str>) -> Result<Vec<String>, String> {
    let ids = match target(input) {
        Target::Id(id) => vec![id],
        Target::Folder(folder) => vec![package_of_folder(&folder, token).await?],
        Target::PullRequest(number) => packages_of_pull_request(number, token).await?,
        Target::Repo { owner, name } => {
            github::validate_github_name(&owner, "owner")?;
            github::validate_github_name(&name, "repo")?;
            packages_of_repo(&owner, &name, token).await?
        }
        Target::Unknown => Vec::new(),
    };
    if ids.is_empty() {
        return Err("No package was found for this URL. Enter the package identifier, or a URL of winget-pkgs or of the GitHub repository.".to_string());
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(input: &str) -> Option<String> {
        match target(input) {
            Target::Id(id) => Some(id),
            _ => None,
        }
    }

    fn folder(input: &str) -> Option<String> {
        match target(input) {
            Target::Folder(folder) => Some(folder.join("/")),
            _ => None,
        }
    }

    #[test]
    fn identifiers_are_taken_as_they_are() {
        for input in ["Mozilla.Firefox", "  Mozilla.Firefox\n", "\"Mozilla.Firefox\""] {
            assert_eq!(id(input).as_deref(), Some("Mozilla.Firefox"), "{input}");
        }
        assert_eq!(id("Notepad++.Notepad++").as_deref(), Some("Notepad++.Notepad++"));
        assert_eq!(id("C# tool").as_deref(), Some("C# tool"));
    }

    #[test]
    fn urls_of_winget_pkgs() {
        let base = "https://github.com/microsoft/winget-pkgs";
        for url in [
            format!("{base}/tree/master/manifests/m/Mozilla/Firefox"),
            format!("{base}/tree/master/manifests/m/Mozilla/Firefox/?tab=readme#top"),
            "github.com/someone/winget-pkgs/tree/my/branch/manifests/m/Mozilla/Firefox".to_string(),
            "manifests/m/Mozilla/Firefox".to_string(),
        ] {
            assert_eq!(folder(&url).as_deref(), Some("Mozilla/Firefox"), "{url}");
        }
        assert_eq!(folder(&format!("{base}/tree/master/manifests/o/OpenJS/NodeJS/22/22.1.0")).as_deref(), Some("OpenJS/NodeJS/22/22.1.0"));
        assert_eq!(folder(&format!("{base}/tree/master/manifests/n/Notepad%2B%2B/Notepad%2B%2B")).as_deref(), Some("Notepad++/Notepad++"));

        for file in ["A.B.C.yaml", "A.B.C.installer.yaml", "A.B.C.locale.zh-CN.yaml"] {
            assert_eq!(id(&format!("{base}/blob/master/manifests/a/A/B/C/1.0/{file}")).as_deref(), Some("A.B.C"));
            assert_eq!(id(&format!("https://raw.githubusercontent.com/microsoft/winget-pkgs/master/manifests/a/A/B/C/1.0/{file}")).as_deref(), Some("A.B.C"));
        }
        assert_eq!(target(&format!("{base}/pull/506968/files")), Target::PullRequest(506968));
        for path in ["", "/issues/1", "/pull/new", "/tree/master/manifests/m", "/tree/master/manifests/m/Mozilla"] {
            assert_eq!(target(&format!("{base}{path}")), Target::Unknown, "{path}");
        }
    }

    #[test]
    fn other_urls() {
        for url in [
            "https://github.com/BurntSushi/ripgrep",
            "https://www.github.com/BurntSushi/ripgrep.git",
            "github.com/BurntSushi/ripgrep/",
            "https://github.com/BurntSushi/ripgrep/releases/download/15.0.0/rg.zip",
        ] {
            assert_eq!(target(url), Target::Repo { owner: "BurntSushi".into(), name: "ripgrep".into() }, "{url}");
        }
        assert_eq!(id("https://winstall.app/apps/Mozilla.Firefox").as_deref(), Some("Mozilla.Firefox"));
        assert_eq!(id("https://winget.run/pkg/Mozilla/Firefox").as_deref(), Some("Mozilla.Firefox"));
        for url in ["https://www.7-zip.org/", "https://example.com/a/setup.exe", "https://github.com/microsoft", "//", "/"] {
            assert_eq!(target(url), Target::Unknown, "{url}");
        }
    }

    #[test]
    fn titles_and_manifests() {
        assert_eq!(named_version("New version: A.B.C version 1.2"), Some(("A.B.C", "1.2")));
        assert_eq!(named_version("Update: jqlang.jq version 1.8.2 (add arm64 installer)"), Some(("jqlang.jq", "1.8.2")));
        for title in ["Add x86 installer to jqlang.jq manifest", "New version: A.B version", "Fix typo.", ""] {
            assert_eq!(named_version(title), None, "{title}");
        }

        let manifest = "InstallerUrl: https://github.com/BurntSushi/ripgrep/releases/download/15/rg.zip";
        assert!(mentions_repo(manifest, "burntsushi", "ripgrep"));
        assert!(mentions_repo("PackageUrl: https://github.com/a/b", "a", "b"));
        assert!(!mentions_repo("https://github.com/a/b-c/x https://github.com/a/b.c", "a", "b"));
    }

    #[tokio::test]
    #[ignore = "needs the network"]
    async fn real_urls() {
        let base = "https://github.com/microsoft/winget-pkgs";
        for (url, expected) in [
            (format!("{base}/tree/master/manifests/m/Mozilla/Firefox"), vec!["Mozilla.Firefox"]),
            (format!("{base}/tree/master/manifests/o/OpenJS/NodeJS/22"), vec!["OpenJS.NodeJS.22"]),
            (format!("{base}/tree/master/manifests/d/Drrakendu78/UniCreate/1.0.9"), vec!["Drrakendu78.UniCreate"]),
            (format!("{base}/tree/master/manifests/d/Drrakendu78/UniCreate/0.0.0"), vec!["Drrakendu78.UniCreate"]),
            (format!("{base}/pull/506968"), vec!["LwkMoon.LwkNotch"]),
            ("https://github.com/drrakendu78/UniCreate".into(), vec!["Drrakendu78.UniCreate"]),
            ("https://github.com/jqlang/jq/releases/latest".into(), vec!["jqlang.jq"]),
            ("https://github.com/BurntSushi/ripgrep".into(), vec!["BurntSushi.ripgrep.GNU", "BurntSushi.ripgrep.MSVC"]),
        ] {
            let found = find_packages(&url, None).await;
            println!("{url} -> {found:?}");
            assert_eq!(found.unwrap(), expected, "{url}");
        }
        assert!(find_packages("https://www.7-zip.org/", None).await.is_err());
    }
}
