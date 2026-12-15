use futures_util::future::{join_all, try_join_all};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT};
use reqwest::{Client, Method, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Mutex;

use crate::carried_fields::{InstallerFields, LocaleFields};
use crate::hash::{detect_architecture, detect_installer_type, safe_name};
use crate::submission::{self, Confirmations};
use crate::winget_version;
use crate::yaml_generator::{InstallerDefaults, InstallerSwitches, LocaleData, YamlFile};

const API: &str = "https://api.github.com";
const WINGET_PKGS: &str = "https://api.github.com/repos/microsoft/winget-pkgs";
pub const CONTENTS: &str = "https://api.github.com/repos/microsoft/winget-pkgs/contents/manifests";

// GitHub OAuth App Client ID — public, safe to hardcode
const GITHUB_CLIENT_ID: &str = "Ov23liEtB73yhdcAHuOR";

// ── Requests ─────────────────────────────────────────────

static CLIENT: Mutex<Option<Client>> = Mutex::new(None);

fn build_client(proxy_url: &str) -> Client {
    let mut builder = Client::builder()
        .user_agent("UniCreate/1.0")
        .default_headers(HeaderMap::from_iter([(
            ACCEPT,
            HeaderValue::from_static("application/vnd.github.v3+json"),
        )]))
        .timeout(std::time::Duration::from_secs(30))
        .connect_timeout(std::time::Duration::from_secs(10));
    if !proxy_url.is_empty() {
        if let Ok(proxy) = reqwest::Proxy::all(proxy_url) {
            builder = builder.proxy(proxy);
        }
    }
    builder.build().unwrap_or_default()
}

/// The proxy for all requests that follow. Empty: none.
pub fn set_proxy_url(url: &str) {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(build_client(url.trim()));
}

/// Shared, because it keeps the connections open.
fn http_client() -> Client {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| build_client("")).clone()
}

fn request(method: Method, url: &str, token: Option<&str>) -> RequestBuilder {
    let request = http_client().request(method, url);
    match token.map(str::trim).filter(|token| !token.is_empty()) {
        Some(token) => request.bearer_auth(token),
        None => request,
    }
}

/// None when there is nothing at this address.
pub async fn get_optional<T: DeserializeOwned>(url: &str, token: Option<&str>) -> Result<Option<T>, String> {
    let resp = request(Method::GET, url, token).send().await.map_err(|e| format!("Request failed: {}", e))?;
    match resp.status() {
        StatusCode::NOT_FOUND => Ok(None),
        StatusCode::UNAUTHORIZED => Err("Invalid token (HTTP 401)".to_string()),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            Err("GitHub API rate limit exceeded. Please sign in with GitHub to increase the limit.".to_string())
        }
        status if !status.is_success() => Err(format!("GitHub API error (HTTP {})", status.as_u16())),
        _ => resp.json().await.map(Some).map_err(|e| format!("Parse error: {}", e)),
    }
}

pub async fn get<T: DeserializeOwned>(url: &str, token: Option<&str>) -> Result<T, String> {
    get_optional(url, token).await?.ok_or_else(|| "GitHub API error (HTTP 404)".to_string())
}

/// `step` names the request in the error message.
async fn post<T: DeserializeOwned>(step: &str, url: &str, token: &str, body: Value) -> Result<T, String> {
    let resp = request(Method::POST, url, Some(token))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("{step} failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("{step} failed: (HTTP {})", resp.status().as_u16()));
    }
    resp.json().await.map_err(|e| format!("{step} failed: {e}"))
}

/// A file of winget-pkgs, below `manifests`. This server does not count for the limit of the API.
pub async fn fetch_manifest(path: &str) -> Result<String, String> {
    let url = format!("https://raw.githubusercontent.com/microsoft/winget-pkgs/master/manifests/{path}");
    let resp = request(Method::GET, &url, None).send().await.map_err(|e| format!("Request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API error (HTTP {})", resp.status().as_u16()));
    }
    // Many of these files have Windows line ends, the new ones have not: they are compared later.
    let text = resp.text().await.map_err(|e| format!("Parse error: {}", e))?;
    Ok(text.replace("\r\n", "\n"))
}

// ── Names ────────────────────────────────────────────────

pub fn validate_github_name(name: &str, label: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 100 {
        return Err(format!("Invalid {}", label));
    }
    if !name.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c)) {
        return Err(format!("{} contains invalid characters", label));
    }
    Ok(())
}

pub fn validate_package_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 128 {
        return Err("Package identifier must be between 1 and 128 characters".to_string());
    }
    if !id.chars().all(|c| c.is_alphanumeric() || ".-_+".contains(c)) {
        return Err("Package identifier contains invalid characters".to_string());
    }
    if id.contains("..") || id.starts_with('.') || id.ends_with('.') {
        return Err("Invalid package identifier format".to_string());
    }
    if !id.contains('.') {
        return Err("Package identifier must have at least Publisher.Package format".to_string());
    }
    Ok(())
}

pub fn validate_version(version: &str) -> Result<(), String> {
    if version.is_empty() || version.len() > 64 {
        return Err("Version must be between 1 and 64 characters".to_string());
    }
    if version.contains("..") || !version.chars().all(|c| c.is_alphanumeric() || ".-_+".contains(c)) {
        return Err("Version contains invalid characters".to_string());
    }
    Ok(())
}

/// Where a package is in winget-pkgs: `m/Mozilla/Firefox`.
pub fn package_path(package_id: &str) -> String {
    let letter = package_id.chars().next().unwrap_or('_').to_lowercase();
    format!("{letter}/{}", package_id.replace('.', "/"))
}

/// Owner, repository and release tag in a GitHub URL.
fn parse_github_url(url: &str) -> Option<(&str, &str, Option<String>)> {
    let parts: Vec<&str> = url.trim_end_matches('/').split('/').skip_while(|part| *part != "github.com").collect();
    let [_, owner, repo, rest @ ..] = &parts[..] else {
        return None;
    };
    let tag = match rest {
        // A tag may contain slashes: @scope/app@1.0
        ["releases", "download", tag @ .., _file] if !tag.is_empty() => Some(tag.join("/")),
        ["releases", "download" | "tag", tag, ..] => Some(tag.to_string()),
        _ => None,
    };
    Some((owner, repo, tag))
}

/// The version that a tag such as `v1.0` stands for.
fn clean_version(tag: &str) -> String {
    tag.strip_prefix(['v', 'V']).unwrap_or(tag).to_string()
}

fn is_github_download(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|url| {
        let host = url.host_str().unwrap_or_default();
        url.scheme() == "https"
            && (host == "github.com" || host.ends_with(".github.com") || host.ends_with(".githubusercontent.com"))
    })
}

// ── Repositories and releases ────────────────────────────

#[derive(Debug, Deserialize)]
pub struct Account {
    pub login: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRepo {
    name: String,
    full_name: String,
    owner: Account,
    html_url: String,
    description: Option<String>,
    homepage: Option<String>,
    #[serde(default)]
    topics: Vec<String>,
    license: Option<GitHubLicense>,
    #[serde(default)]
    fork: bool,
}

#[derive(Debug, Deserialize)]
struct GitHubLicense {
    spdx_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    body: Option<String>,
    html_url: String,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RepoMetadata {
    pub owner: String,
    pub repo_name: String,
    pub description: Option<String>,
    pub license: Option<String>,
    pub homepage: Option<String>,
    pub html_url: String,
    pub topics: Vec<String>,
    pub version: Option<String>,
    pub release_notes: Option<String>,
    pub release_url: Option<String>,
    pub release_date: Option<String>,
}

pub async fn fetch_repo_metadata(url: &str, token: Option<&str>) -> Result<RepoMetadata, String> {
    let (owner, repo, tag) = parse_github_url(url).ok_or("Not a GitHub URL")?;
    validate_github_name(owner, "owner")?;
    validate_github_name(repo, "repo")?;
    if tag.as_ref().is_some_and(|tag| tag.is_empty() || tag.contains("..") || tag.contains(['\\', '?', '#', '%'])) {
        return Err("Invalid release tag".to_string());
    }

    let address = format!("{API}/repos/{owner}/{repo}");
    let release_address = match &tag {
        Some(tag) => format!("{address}/releases/tags/{tag}"),
        None => format!("{address}/releases/latest"),
    };
    let info: GitHubRepo = get(&address, token).await?;
    // Not every repository has releases.
    let release = get::<GitHubRelease>(&release_address, token).await.ok();
    let version = release.as_ref().map(|release| &release.tag_name).or(tag.as_ref()).map(|tag| clean_version(tag));
    let (release_notes, release_url, release_date) = match release {
        Some(release) => (release.body, Some(release.html_url), release.published_at),
        None => (None, None, None),
    };

    Ok(RepoMetadata {
        owner: info.owner.login,
        repo_name: info.name,
        description: info.description,
        license: info.license.and_then(|l| l.spdx_id).filter(|s| s != "NOASSERTION"),
        homepage: info.homepage.filter(|s| !s.is_empty()),
        html_url: info.html_url,
        topics: info.topics,
        version,
        release_notes,
        release_url,
        // "2026-05-13T19:08:05Z"
        release_date: release_date.and_then(|date| Some(date.get(..10)?.to_string())),
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserRepoInfo {
    pub owner: String,
    pub name: String,
    pub full_name: String,
}

/// The repositories of the user, the most recently changed ones first.
pub async fn fetch_user_repos(token: &str, limit: u32) -> Result<Vec<UserRepoInfo>, String> {
    let url = format!("{API}/user/repos?sort=pushed&per_page={}&affiliation=owner", limit.clamp(1, 30));
    let repos: Vec<GitHubRepo> = get(&url, Some(token)).await?;
    Ok(repos
        .into_iter()
        // The one named like the user is the profile page: it never has releases.
        .filter(|repo| !repo.fork && !repo.name.eq_ignore_ascii_case(&repo.owner.login))
        .map(|repo| UserRepoInfo { owner: repo.owner.login, name: repo.name, full_name: repo.full_name })
        .collect())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    /// What the file name says.
    pub detected_type: String,
    pub detected_arch: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoReleaseInfo {
    pub tag: String,
    pub assets: Vec<ReleaseAssetInfo>,
}

/// The newest releases that have installers.
pub async fn fetch_repo_releases(owner: &str, repo: &str, count: u32) -> Result<Vec<RepoReleaseInfo>, String> {
    validate_github_name(owner, "owner")?;
    validate_github_name(repo, "repo")?;
    let url = format!("{API}/repos/{owner}/{repo}/releases?per_page={}", count.clamp(1, 5));
    let releases: Vec<GitHubRelease> = get(&url, None).await?;
    let installer = |asset: GitHubReleaseAsset| {
        Some(ReleaseAssetInfo {
            detected_type: detect_installer_type(&asset.name)
                .filter(|_| is_github_download(&asset.browser_download_url))?,
            detected_arch: detect_architecture(&asset.name),
            name: asset.name,
            download_url: asset.browser_download_url,
        })
    };
    Ok(releases
        .into_iter()
        .map(|release| RepoReleaseInfo {
            tag: release.tag_name,
            assets: release.assets.into_iter().filter_map(installer).collect(),
        })
        .filter(|release| !release.assets.is_empty())
        .collect())
}

// ── Updates of UniCreate ─────────────────────────────────

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub download_url: Option<String>,
    pub download_name: Option<String>,
}

/// The setup program in a release of UniCreate.
fn pick_setup(assets: Vec<GitHubReleaseAsset>) -> Option<GitHubReleaseAsset> {
    let score = |name: &str| -> i32 {
        let name = name.to_ascii_lowercase();
        [
            (100, &[".exe"][..]),
            (40, &["setup", "installer"]),
            (10, &["x64", "amd64", "win64"]),
            (-4, &["arm"]),
            (-12, &["portable"]),
            (-50, &["debug", "symbols", "pdb"]),
        ]
        .into_iter()
        .filter(|(_, words)| words.iter().any(|word| name.contains(word)))
        .map(|(points, _)| points)
        .sum()
    };
    assets
        .into_iter()
        .filter(|asset| matches!(detect_installer_type(&asset.name).as_deref(), Some("exe" | "portable" | "msi")))
        .filter(|asset| is_github_download(&asset.browser_download_url))
        .max_by_key(|asset| score(&asset.name))
}

pub async fn check_app_update() -> Result<AppUpdateInfo, String> {
    let release: GitHubRelease = get(&format!("{API}/repos/drrakendu78/UniCreate/releases/latest"), None).await?;
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let latest_version = clean_version(&release.tag_name);
    let (download_url, download_name) =
        pick_setup(release.assets).map(|asset| (asset.browser_download_url, asset.name)).unzip();
    Ok(AppUpdateInfo {
        has_update: winget_version::compare(&latest_version, &current_version).is_gt(),
        current_version,
        latest_version,
        release_notes: release.body,
        published_at: release.published_at,
        download_url,
        download_name,
    })
}

/// Starts the updater, which waits for this process to end.
pub fn start_silent_update(download_url: &str, file_name: &str) -> Result<(), String> {
    if !download_url.starts_with("https://") {
        return Err("Update URL must use https://".to_string());
    }
    let file_name = safe_name(file_name);
    if file_name.starts_with('-') || file_name.contains('\0') {
        return Err("Invalid update file name".to_string());
    }

    let app = std::env::current_exe().map_err(|e| format!("Cannot start updater: {}", e))?;
    let updater = app.with_file_name("UniCreate-Updater.exe");
    if !updater.exists() {
        return Err("Updater not found. Please reinstall the application.".to_string());
    }
    std::process::Command::new(updater)
        .args(["--url", download_url, "--name", &file_name, "--pid", &std::process::id().to_string(), "--app"])
        .arg(app)
        .spawn()
        .map_err(|e| {
            // ERROR_ELEVATION_REQUIRED (740): Windows installer-detection heuristic
            // auto-elevates any .exe whose name contains "updater" / "setup" / "install".
            // Running the updater from a non-admin process fails with this code.
            if e.raw_os_error() == Some(740) {
                "Update requires administrator privileges. Please restart UniCreate as administrator and try again."
                    .to_string()
            } else {
                format!("Cannot start updater: {}", e)
            }
        })?;
    Ok(())
}

// ── Published packages ───────────────────────────────────

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExistingManifest {
    pub package_identifier: String,
    pub latest_version: String,
    #[serde(rename = "minimumOSVersion")]
    pub minimum_os_version: Option<String>,
    pub installer_defaults: Option<InstallerDefaults>,
    pub installer_templates: Vec<ExistingInstallerTemplate>,
    /// The default one.
    pub locale: LocaleData,
    pub additional_locales: Vec<LocaleData>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExistingInstallerTemplate {
    pub architecture: String,
    pub installer_type: Option<String>,
    pub installer_locale: Option<String>,
    pub scope: Option<String>,
    pub installer_switches: Option<InstallerSwitches>,
    pub install_modes: Option<Vec<String>>,
    pub product_code: Option<String>,
    pub upgrade_behavior: Option<String>,
    pub elevation_requirement: Option<String>,
    /// Only those the installer has itself: the shared ones are in the defaults.
    pub carried_fields: Option<InstallerFields>,
}

#[derive(Debug, Deserialize)]
pub struct GitHubContentItem {
    pub name: String,
    #[serde(rename = "type")]
    pub item_type: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct YamlVersionManifest {
    package_identifier: Option<String>,
    default_locale: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct YamlInstallerManifest {
    #[serde(rename = "MinimumOSVersion")]
    minimum_os_version: Option<String>,
    installer_locale: Option<String>,
    installer_type: Option<String>,
    scope: Option<String>,
    installer_switches: Option<YamlInstallerSwitches>,
    install_modes: Option<Vec<String>>,
    upgrade_behavior: Option<String>,
    elevation_requirement: Option<String>,
    #[serde(default)]
    installers: Vec<YamlInstallerEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct YamlInstallerEntry {
    architecture: String,
    installer_type: Option<String>,
    installer_locale: Option<String>,
    scope: Option<String>,
    installer_switches: Option<YamlInstallerSwitches>,
    install_modes: Option<Vec<String>>,
    product_code: Option<String>,
    upgrade_behavior: Option<String>,
    elevation_requirement: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "PascalCase")]
struct YamlInstallerSwitches {
    silent: Option<String>,
    silent_with_progress: Option<String>,
    interactive: Option<String>,
    install_location: Option<String>,
    log: Option<String>,
    upgrade: Option<String>,
    custom: Option<String>,
    repair: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct YamlLocaleManifest {
    package_locale: Option<String>,
    publisher: Option<String>,
    publisher_url: Option<String>,
    publisher_support_url: Option<String>,
    privacy_url: Option<String>,
    author: Option<String>,
    package_name: Option<String>,
    package_url: Option<String>,
    license: Option<String>,
    license_url: Option<String>,
    copyright: Option<String>,
    copyright_url: Option<String>,
    short_description: Option<String>,
    description: Option<String>,
    moniker: Option<String>,
    tags: Option<Vec<String>>,
    release_notes: Option<String>,
    release_notes_url: Option<String>,
    release_date: Option<String>,
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn normalize_vec(value: Option<Vec<String>>) -> Option<Vec<String>> {
    let values: Vec<String> = value
        .unwrap_or_default()
        .into_iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect();
    if values.is_empty() {
        None
    } else {
        Some(values)
    }
}

fn map_switches(value: Option<YamlInstallerSwitches>) -> Option<InstallerSwitches> {
    let switches = value?;
    Some(InstallerSwitches {
        silent: normalize_optional(switches.silent),
        silent_with_progress: normalize_optional(switches.silent_with_progress),
        interactive: normalize_optional(switches.interactive),
        install_location: normalize_optional(switches.install_location),
        log: normalize_optional(switches.log),
        upgrade: normalize_optional(switches.upgrade),
        custom: normalize_optional(switches.custom),
        repair: normalize_optional(switches.repair),
    })
    .filter(|switches| !switches.is_empty())
}

/// winget gives an installer each shared argument it does not set itself.
fn merge_switches(own: Option<InstallerSwitches>, shared: Option<&InstallerSwitches>) -> Option<InstallerSwitches> {
    let (Some(own), Some(shared)) = (&own, shared) else {
        return own.or_else(|| shared.cloned());
    };
    let pick = |own: &Option<String>, shared: &Option<String>| own.as_ref().or(shared.as_ref()).cloned();
    Some(InstallerSwitches {
        silent: pick(&own.silent, &shared.silent),
        silent_with_progress: pick(&own.silent_with_progress, &shared.silent_with_progress),
        interactive: pick(&own.interactive, &shared.interactive),
        install_location: pick(&own.install_location, &shared.install_location),
        log: pick(&own.log, &shared.log),
        upgrade: pick(&own.upgrade, &shared.upgrade),
        custom: pick(&own.custom, &shared.custom),
        repair: pick(&own.repair, &shared.repair),
    })
}

fn has_installer_defaults(defaults: &InstallerDefaults) -> bool {
    defaults.installer_locale.is_some()
        || defaults.installer_type.is_some()
        || defaults.scope.is_some()
        || defaults.installer_switches.is_some()
        || defaults.install_modes.is_some()
        || defaults.upgrade_behavior.is_some()
        || defaults.elevation_requirement.is_some()
        || defaults.carried_fields.is_some()
}

fn parse_locale_manifest(yaml: &str) -> Result<LocaleData, String> {
    let parse_error = |e| format!("Locale YAML parse error: {}", e);
    let parsed: YamlLocaleManifest = serde_yaml::from_str(yaml).map_err(parse_error)?;

    Ok(LocaleData {
        package_locale: normalize_optional(parsed.package_locale)
            .unwrap_or_else(|| "en-US".to_string()),
        publisher: normalize_optional(parsed.publisher).unwrap_or_default(),
        publisher_url: normalize_optional(parsed.publisher_url),
        publisher_support_url: normalize_optional(parsed.publisher_support_url),
        privacy_url: normalize_optional(parsed.privacy_url),
        author: normalize_optional(parsed.author),
        package_name: normalize_optional(parsed.package_name).unwrap_or_default(),
        package_url: normalize_optional(parsed.package_url),
        license: normalize_optional(parsed.license).unwrap_or_default(),
        license_url: normalize_optional(parsed.license_url),
        copyright: normalize_optional(parsed.copyright),
        copyright_url: normalize_optional(parsed.copyright_url),
        short_description: normalize_optional(parsed.short_description).unwrap_or_default(),
        description: normalize_optional(parsed.description),
        moniker: normalize_optional(parsed.moniker),
        tags: normalize_vec(parsed.tags),
        release_notes: normalize_optional(parsed.release_notes),
        release_notes_url: normalize_optional(parsed.release_notes_url),
        release_date: normalize_optional(parsed.release_date),
        carried_fields: LocaleFields::from_yaml(yaml).map_err(parse_error)?,
    })
}

/// The folder of a package below `manifests` and what it contains, also when the letter case of
/// the identifier is not the right one. None when there is no such package.
async fn find_package_folder(
    package_id: &str,
    token: Option<&str>,
) -> Result<Option<(String, Vec<GitHubContentItem>)>, String> {
    let path = package_path(package_id);
    if let Some(content) = get_optional(&format!("{CONTENTS}/{path}"), token).await? {
        return Ok(Some((path, content)));
    }
    let mut segments = path.split('/');
    let mut folder = segments.next().unwrap_or_default().to_string();
    for segment in segments {
        let items: Vec<GitHubContentItem> =
            get_optional(&format!("{CONTENTS}/{folder}"), token).await?.unwrap_or_default();
        match items.iter().find(|item| item.item_type == "dir" && item.name.eq_ignore_ascii_case(segment)) {
            Some(found) => folder = format!("{folder}/{}", found.name),
            None => return Ok(None),
        }
    }
    let content = get_optional(&format!("{CONTENTS}/{folder}"), token).await?;
    Ok(content.map(|content| (folder, content)))
}

pub async fn check_package_exists(package_id: &str, token: Option<&str>) -> Result<bool, String> {
    validate_package_id(package_id)?;
    Ok(find_package_folder(package_id, token).await?.is_some())
}

/// A package folder has a folder for each version, and one for each package whose identifier
/// starts with its own: `Insiders` in `Microsoft/VisualStudioCode`. Their names do not always
/// tell them apart (`22` is a package in `OpenJS/NodeJS`), but only a version has manifests.
fn is_version_folder(files: &[GitHubContentItem], package_id: &str) -> bool {
    let manifest = format!("{package_id}.yaml");
    files.iter().any(|f| f.item_type == "file" && f.name.eq_ignore_ascii_case(&manifest))
}

/// How many folders are looked into to find the latest version. The first one is nearly always
/// right: names without a number, as most packages have, come last.
const MAX_VERSION_FOLDERS: usize = 20;

/// The latest version among the content of a package folder, and the files of its manifest.
async fn find_latest_version(
    package_url: &str,
    token: Option<&str>,
    package_id: &str,
    content: &[GitHubContentItem],
) -> Result<(String, Vec<GitHubContentItem>), String> {
    let mut folders: Vec<&str> =
        content.iter().filter(|item| item.item_type == "dir").map(|item| item.name.as_str()).collect();
    folders.sort_by(|a, b| winget_version::compare(b, a));

    for folder in folders.into_iter().take(MAX_VERSION_FOLDERS) {
        // The name comes from the API: check it before using it in a URL.
        validate_version(folder)?;
        let files: Vec<GitHubContentItem> = get(&format!("{package_url}/{folder}"), token).await?;
        if is_version_folder(&files, package_id) {
            return Ok((folder.to_string(), files));
        }
    }
    Err("No versions found".to_string())
}

/// The manifest files in the folder of a version.
async fn read_files(folder: &str, files: Vec<GitHubContentItem>) -> Result<Vec<YamlFile>, String> {
    let names = files.into_iter().map(|file| file.name).filter(|name| {
        name.ends_with(".yaml") && !name.contains("..") && !name.contains(['/', '\\', '?', '#', '%'])
    });
    try_join_all(names.map(|file_name| async move {
        let content = fetch_manifest(&format!("{folder}/{file_name}")).await?;
        Ok(YamlFile { file_name, content })
    }))
    .await
}

pub async fn fetch_existing_manifest(package_id: &str, token: Option<&str>) -> Result<ExistingManifest, String> {
    validate_package_id(package_id)?;
    let (folder, content) = find_package_folder(package_id, token)
        .await?
        .ok_or_else(|| format!("Package '{}' not found in winget-pkgs", package_id))?;
    let (version, files) = find_latest_version(&format!("{CONTENTS}/{folder}"), token, package_id, &content).await?;
    let files = read_files(&format!("{folder}/{version}"), files).await?;
    read_existing_manifest(package_id, version, &files)
}

/// The published manifest of a version, to compare with the new one.
pub async fn fetch_existing_yaml_files(
    package_id: &str,
    version: &str,
    token: Option<&str>,
) -> Result<Vec<YamlFile>, String> {
    validate_package_id(package_id)?;
    validate_version(version)?;
    let folder = format!("{}/{version}", package_path(package_id));
    let files = get_optional(&format!("{CONTENTS}/{folder}"), token)
        .await?
        .ok_or_else(|| format!("Version '{}' not found for '{}'", version, package_id))?;
    read_files(&folder, files).await
}

fn read_existing_manifest(
    package_id: &str,
    latest_version: String,
    files: &[YamlFile],
) -> Result<ExistingManifest, String> {
    let (locales, others): (Vec<_>, Vec<_>) = files.iter().partition(|file| file.file_name.contains(".locale."));
    let (installer, version): (Vec<_>, Vec<_>) =
        others.into_iter().partition(|file| file.file_name.ends_with(".installer.yaml"));

    let version: YamlVersionManifest = match version.first() {
        Some(file) => serde_yaml::from_str(&file.content).map_err(|e| format!("Version YAML parse error: {}", e))?,
        None => Default::default(),
    };

    let mut minimum_os_version = None;
    let mut installer_defaults = None;
    let mut installer_templates = Vec::new();

    if let Some(file) = installer.first() {
        let parse_error = |e| format!("Installer YAML parse error: {}", e);
        let manifest: YamlInstallerManifest = serde_yaml::from_str(&file.content).map_err(parse_error)?;
        let (shared_fields, own_fields) =
            InstallerFields::from_yaml(&file.content, &latest_version).map_err(parse_error)?;

        minimum_os_version = normalize_optional(manifest.minimum_os_version);
        let defaults = InstallerDefaults {
            installer_locale: normalize_optional(manifest.installer_locale),
            installer_type: normalize_optional(manifest.installer_type),
            scope: normalize_optional(manifest.scope),
            installer_switches: map_switches(manifest.installer_switches),
            install_modes: normalize_vec(manifest.install_modes),
            upgrade_behavior: normalize_optional(manifest.upgrade_behavior),
            elevation_requirement: normalize_optional(manifest.elevation_requirement),
            carried_fields: shared_fields,
        };

        for (entry, carried_fields) in manifest.installers.into_iter().zip(own_fields) {
            let architecture = entry.architecture.trim().to_string();
            if architecture.is_empty() {
                continue;
            }
            let own_or = |own, shared: &Option<String>| normalize_optional(own).or_else(|| shared.clone());
            installer_templates.push(ExistingInstallerTemplate {
                architecture,
                installer_type: own_or(entry.installer_type, &defaults.installer_type),
                installer_locale: own_or(entry.installer_locale, &defaults.installer_locale),
                scope: own_or(entry.scope, &defaults.scope),
                installer_switches: merge_switches(
                    map_switches(entry.installer_switches),
                    defaults.installer_switches.as_ref(),
                ),
                install_modes: normalize_vec(entry.install_modes).or_else(|| defaults.install_modes.clone()),
                product_code: normalize_optional(entry.product_code),
                upgrade_behavior: own_or(entry.upgrade_behavior, &defaults.upgrade_behavior),
                elevation_requirement: own_or(entry.elevation_requirement, &defaults.elevation_requirement),
                carried_fields,
            });
        }

        installer_defaults = Some(defaults).filter(has_installer_defaults);
    }

    let mut additional_locales =
        locales.iter().map(|file| parse_locale_manifest(&file.content)).collect::<Result<Vec<_>, _>>()?;
    if additional_locales.is_empty() {
        return Err("No locale file found".to_string());
    }
    let default_locale = normalize_optional(version.default_locale).unwrap_or_default();
    let is_default = |locale: &LocaleData| locale.package_locale.eq_ignore_ascii_case(&default_locale);
    let locale = additional_locales.remove(additional_locales.iter().position(is_default).unwrap_or(0));

    Ok(ExistingManifest {
        // The user may have typed it in another letter case.
        package_identifier: normalize_optional(version.package_identifier).unwrap_or_else(|| package_id.to_string()),
        latest_version,
        minimum_os_version,
        installer_defaults,
        installer_templates,
        locale,
        additional_locales,
    })
}

// ── Pull requests ────────────────────────────────────────

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PrLiveStatus {
    pub pr_url: String,
    pub status: String,
    pub has_issues: bool,
    pub mergeable_state: Option<String>,
}

/// Address of a pull request in the API.
fn pr_endpoint(pr_url: &str) -> Option<String> {
    let path: Vec<&str> = pr_url.trim().strip_prefix("https://github.com/")?.split(['/', '?', '#']).collect();
    let [owner, repo, "pull", number, ..] = path[..] else {
        return None;
    };
    validate_github_name(owner, "owner").ok()?;
    validate_github_name(repo, "repo").ok()?;
    Some(format!("{API}/repos/{owner}/{repo}/pulls/{}", number.parse::<u64>().ok()?))
}

async fn fetch_pr_status(pr_url: &str, token: Option<&str>) -> PrLiveStatus {
    #[derive(Deserialize)]
    struct State {
        state: String,
        merged_at: Option<String>,
        #[serde(default)]
        draft: bool,
        mergeable_state: Option<String>,
    }
    let unknown = |reason: Option<&str>| PrLiveStatus {
        pr_url: pr_url.to_string(),
        status: "unknown".to_string(),
        has_issues: true,
        mergeable_state: reason.map(str::to_string),
    };

    let Some(endpoint) = pr_endpoint(pr_url) else {
        return unknown(Some("invalid-url"));
    };
    let pr = match get::<State>(&endpoint, token).await {
        // Anyone can see it, so an expired session does not matter.
        Err(_) if token.is_some() => get(&endpoint, None).await,
        pr => pr,
    };
    let Ok(pr) = pr else {
        return unknown(None);
    };
    let status = if pr.merged_at.is_some() { "merged".to_string() } else { pr.state };
    PrLiveStatus {
        pr_url: pr_url.to_string(),
        // "blocked" (often waiting for a review or checks) and "behind" are not treated as errors.
        has_issues: status == "closed"
            || (status == "open" && !pr.draft && matches!(pr.mergeable_state.as_deref(), Some("dirty" | "unstable"))),
        status,
        mergeable_state: pr.mergeable_state,
    }
}

pub async fn fetch_pr_statuses(pr_urls: &[String], token: Option<&str>) -> Vec<PrLiveStatus> {
    // The home page asks every 30 seconds, and the API allows 5000 requests an hour.
    join_all(pr_urls.iter().take(20).map(|url| fetch_pr_status(url, token))).await
}

/// As the search on GitHub describes it.
#[derive(Debug, Serialize, Deserialize)]
pub struct PullRequest {
    #[serde(rename(deserialize = "html_url"))]
    pub url: String,
    pub title: String,
    #[serde(skip_serializing)]
    pub created_at: String,
    #[serde(skip_serializing)]
    pub user: Account,
}

/// The newest pull requests in winget-pkgs that match `query`.
pub async fn search_pull_requests(query: &str, limit: u32, token: Option<&str>) -> Result<Vec<PullRequest>, String> {
    #[derive(Deserialize)]
    struct Found {
        items: Vec<PullRequest>,
    }
    let query = format!("repo:microsoft/winget-pkgs is:pr {query}");
    let url = reqwest::Url::parse_with_params(
        &format!("{API}/search/issues"),
        [("q", query.as_str()), ("sort", "created"), ("order", "desc"), ("per_page", &limit.clamp(1, 100).to_string())],
    )
    .map_err(|e| format!("Request failed: {}", e))?;
    Ok(get::<Found>(url.as_str(), token).await?.items)
}

/// The pull requests that the user made with UniCreate.
pub async fn fetch_unicreate_recent_prs(token: &str, limit: u32) -> Result<Vec<PullRequest>, String> {
    let user = authenticate_github(token).await?;
    validate_github_name(&user.login, "username")?;
    let query = format!("author:{} \"Created with [UniCreate]\"", user.login);
    search_pull_requests(&query, limit, Some(token)).await
}

/// The open pull requests in winget-pkgs for this version of the package.
pub async fn find_open_pull_requests(
    package_id: &str,
    version: &str,
    token: Option<&str>,
) -> Result<Vec<PullRequest>, String> {
    validate_package_id(package_id)?;
    let mut found = search_pull_requests(&format!("is:open in:title \"{package_id}\""), 100, token).await?;
    found.retain(|pr| submission::is_same_change(&pr.title, package_id, version));
    Ok(found)
}

/// The paths of the files that a pull request in winget-pkgs changes.
pub async fn pull_request_files(number: u64, token: Option<&str>) -> Result<Vec<String>, String> {
    #[derive(Deserialize)]
    struct File {
        filename: String,
    }
    let files: Vec<File> = get(&format!("{WINGET_PKGS}/pulls/{number}/files?per_page=100"), token).await?;
    Ok(files.into_iter().map(|file| file.filename).collect())
}

// ── Sign-in ──────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct GitHubUser {
    pub login: String,
    pub avatar_url: String,
}

pub async fn authenticate_github(token: &str) -> Result<GitHubUser, String> {
    if token.trim().is_empty() {
        return Err("Missing token".to_string());
    }
    get(&format!("{API}/user"), Some(token)).await
}

fn default_interval() -> u64 {
    5
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct DeviceFlowStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default = "default_interval")]
    pub interval: u64,
}

async fn device_flow<T: DeserializeOwned>(path: &str, form: &[(&str, &str)]) -> Result<T, String> {
    let resp = request(Method::POST, &format!("https://github.com/login/{path}"), None)
        .header(ACCEPT, "application/json")
        .form(form)
        .send()
        .await
        .map_err(|e| format!("Request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub device flow returned HTTP {}", resp.status()));
    }
    resp.json().await.map_err(|e| format!("Parse error: {}", e))
}

/// Step 1: Start device flow — returns a user code to show + a device code to poll with
pub async fn start_device_flow() -> Result<DeviceFlowStart, String> {
    device_flow("device/code", &[("client_id", GITHUB_CLIENT_ID), ("scope", "public_repo")]).await
}

/// Step 2: Poll for access token — returns the token once user has authorized, or an error string
pub async fn poll_device_flow(device_code: &str) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Answer {
        access_token: Option<String>,
        error: Option<String>,
    }
    let form = [
        ("client_id", GITHUB_CLIENT_ID),
        ("device_code", device_code),
        ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
    ];
    let answer: Answer = device_flow("oauth/access_token", &form).await?;
    if let Some(token) = answer.access_token {
        return Ok(token);
    }
    let error = match answer.error.as_deref() {
        Some("authorization_pending") => "pending",
        Some("slow_down") => "slow_down",
        Some("expired_token") => "The code has expired. Please try again.",
        Some("access_denied") => "Access was denied by the user.",
        Some(_) => "Unexpected authentication error. Please try again.",
        None => "Unexpected response from GitHub",
    };
    Err(error.to_string())
}

// ── Submission ───────────────────────────────────────────

/// winget-pkgs has two manifest roots: `fonts` only accepts InstallerType `font`
/// (or `zip` with NestedInstallerType `font`), and `manifests` rejects `font`.
/// See microsoft/winget-pkgs doc/Policies.md.
fn manifest_root_folder(yaml_files: &[YamlFile]) -> &'static str {
    let is_font = yaml_files
        .iter()
        .filter(|file| file.file_name.to_ascii_lowercase().ends_with(".installer.yaml"))
        .flat_map(|file| file.content.lines())
        .filter_map(|line| line.trim_start_matches([' ', '-']).split_once(':'))
        .any(|(key, value)| {
            matches!(key.trim(), "InstallerType" | "NestedInstallerType")
                && value.trim().trim_matches(['\'', '"']).eq_ignore_ascii_case("font")
        });
    if is_font { "fonts" } else { "manifests" }
}

pub async fn submit_manifest(
    token: &str,
    yaml_files: &[YamlFile],
    package_id: &str,
    version: &str,
    is_update: bool,
    confirmations: &Confirmations,
) -> Result<String, String> {
    validate_package_id(package_id)?;
    validate_version(version)?;

    // The pull request says that all of this is done, see `pull_request_body`.
    confirmations.check()?;
    let validation = submission::validate(yaml_files).await?;
    if !validation.passed {
        return Err(format!("winget validate failed: {}", validation.output));
    }
    if !validation.current_schema {
        return Err("The manifest does not use the current schema".to_string());
    }
    if let Some(other) = find_open_pull_requests(package_id, version, Some(token)).await?.first() {
        return Err(format!("There already is an open pull request for this version: {}", other.url));
    }

    create_pull_request(API, token, yaml_files, package_id, version, is_update, confirmations.issue).await
}

/// Commits the files to a new branch in the fork of the user, and opens a pull request for it.
async fn create_pull_request(
    api: &str,
    token: &str,
    yaml_files: &[YamlFile],
    package_id: &str,
    version: &str,
    is_update: bool,
    issue: Option<u64>,
) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Object {
        sha: String,
    }
    #[derive(Deserialize)]
    struct Ref {
        object: Object,
    }
    #[derive(Deserialize)]
    struct Created {
        html_url: String,
    }

    let winget_pkgs = format!("{api}/repos/microsoft/winget-pkgs");
    let user = get::<Account>(&format!("{api}/user"), Some(token)).await?.login;
    // Nothing happens when the user already has a fork.
    post::<Value>("Fork", &format!("{winget_pkgs}/forks"), token, json!({})).await?;
    // Wait for fork to be ready
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;

    let fork = format!("{api}/repos/{user}/winget-pkgs/git");
    let base: Ref = get(&format!("{fork}/ref/heads/master"), Some(token))
        .await
        .map_err(|e| format!("Get ref failed: {}", e))?;

    let folder = format!("{}/{}/{version}", manifest_root_folder(yaml_files), package_path(package_id));
    let mut tree = Vec::new();
    for file in yaml_files {
        let content = json!({ "content": file.content, "encoding": "utf-8" });
        let blob: Object = post("Blob create", &format!("{fork}/blobs"), token, content).await?;
        let path = format!("{folder}/{}", file.file_name);
        tree.push(json!({ "path": path, "mode": "100644", "type": "blob", "sha": blob.sha }));
    }
    let tree = json!({ "base_tree": base.object.sha, "tree": tree });
    let tree: Object = post("Tree create", &format!("{fork}/trees"), token, tree).await?;

    let title = format!("New {}: {package_id} version {version}", if is_update { "version" } else { "package" });
    let commit = json!({ "message": title, "tree": tree.sha, "parents": [base.object.sha] });
    let commit: Object = post("Commit create", &format!("{fork}/commits"), token, commit).await?;

    // The time avoids collisions when the same version is submitted again.
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let branch = format!("{package_id}-{version}-{time}").replace('.', "-");
    let new_ref = json!({ "ref": format!("refs/heads/{branch}"), "sha": commit.sha });
    post::<Value>("Branch create", &format!("{fork}/refs"), token, new_ref).await?;

    let pr = json!({
        "title": title,
        "head": format!("{user}:{branch}"),
        "base": "master",
        "body": submission::pull_request_body(package_id, version, is_update, issue),
    });
    Ok(post::<Created>("PR create", &format!("{winget_pkgs}/pulls"), token, pr).await?.html_url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::installer_entry::{build_entry, EntryOptions};
    use crate::manifest_edit::manifest_for_update;
    use crate::yaml_generator::generate_yaml;

    #[test]
    fn release_tags_in_urls() {
        let tag = |path: &str| parse_github_url(&format!("https://github.com/o/r{path}")).unwrap().2;
        assert_eq!(tag("/releases/download/v1.0/a.exe").as_deref(), Some("v1.0"));
        assert_eq!(tag("/releases/download/@scope/app@2.6.11/a.exe").as_deref(), Some("@scope/app@2.6.11"));
        assert_eq!(tag("/releases/tag/v1.0").as_deref(), Some("v1.0"));
        assert_eq!(tag("/releases/latest/download/a.exe"), None);
        assert!(parse_github_url("https://notgithub.com/o/r").is_none());
        assert!(parse_github_url("https://github.com/o").is_none());
    }

    #[test]
    fn addresses_of_pull_requests() {
        let found = pr_endpoint("https://github.com/microsoft/winget-pkgs/pull/12/files?w=1");
        assert_eq!(found.as_deref(), Some("https://api.github.com/repos/microsoft/winget-pkgs/pulls/12"));
        for url in ["https://example.com/a/b/pull/1", "https://github.com/a/b/issues/1", "https://github.com/a/b/pull/x", ""] {
            assert_eq!(pr_endpoint(url), None, "{url}");
        }
    }

    /// Submits a manifest to a server that answers like GitHub, except for the path that ends
    /// with `refused`. Returns what the server was asked for.
    async fn submit_to_fake_github(refused: &'static str) -> (Result<String, String>, Vec<(String, Value)>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        let (sender, requests) = std::sync::mpsc::channel();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = Vec::new();
                let (head, body) = loop {
                    socket.read_buf(&mut request).await.unwrap();
                    let text = String::from_utf8_lossy(&request).to_string();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head.lines().find_map(|line| line.strip_prefix("content-length: ")?.parse().ok());
                        if body.len() >= length.unwrap_or(0) {
                            break (head.to_string(), body.to_string());
                        }
                    }
                };
                assert!(head.contains("authorization: Bearer secret"), "{head}");
                let asked = head.lines().next().unwrap().trim_end_matches(" HTTP/1.1").to_string();
                let answer = match asked.rsplit('/').next().unwrap() {
                    "user" => json!({ "login": "me" }),
                    "master" => json!({ "object": { "sha": "base" } }),
                    "pulls" => json!({ "html_url": "https://github.com/microsoft/winget-pkgs/pull/7" }),
                    object => json!({ "sha": object }),
                }
                .to_string();
                let status = if asked.ends_with(refused) { "401 Unauthorized" } else { "201 Created" };
                sender.send((asked, serde_json::from_str(&body).unwrap_or_default())).unwrap();
                let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close", answer.len());
                socket.write_all(format!("{head}\r\n\r\n{answer}").as_bytes()).await.unwrap();
            }
        });
        let files = ["A.App.yaml", "A.App.installer.yaml"]
            .map(|name| YamlFile { file_name: name.into(), content: format!("# {name}\n") });
        let result = create_pull_request(&api, "secret", &files, "A.App", "1.2", true, Some(5)).await;
        (result, requests.try_iter().collect())
    }

    #[tokio::test]
    async fn a_submission_is_one_commit_in_the_fork_of_the_user() {
        let (result, requests) = submit_to_fake_github("nothing").await;
        assert_eq!(result.as_deref(), Ok("https://github.com/microsoft/winget-pkgs/pull/7"));

        let asked: Vec<&str> = requests.iter().map(|(asked, _)| asked.as_str()).collect();
        assert_eq!(
            asked,
            [
                "GET /user",
                "POST /repos/microsoft/winget-pkgs/forks",
                "GET /repos/me/winget-pkgs/git/ref/heads/master",
                "POST /repos/me/winget-pkgs/git/blobs",
                "POST /repos/me/winget-pkgs/git/blobs",
                "POST /repos/me/winget-pkgs/git/trees",
                "POST /repos/me/winget-pkgs/git/commits",
                "POST /repos/me/winget-pkgs/git/refs",
                "POST /repos/microsoft/winget-pkgs/pulls",
            ]
        );
        let sent = |index: usize| &requests[index].1;
        assert_eq!(*sent(4), json!({ "content": "# A.App.installer.yaml\n", "encoding": "utf-8" }));
        let entry = |name: &str| {
            json!({ "path": format!("manifests/a/A/App/1.2/{name}"), "mode": "100644", "type": "blob", "sha": "blobs" })
        };
        assert_eq!(
            *sent(5),
            json!({ "base_tree": "base", "tree": [entry("A.App.yaml"), entry("A.App.installer.yaml")] })
        );
        let title = "New version: A.App version 1.2";
        assert_eq!(*sent(6), json!({ "message": title, "tree": "trees", "parents": ["base"] }));
        let branch = sent(7)["ref"].as_str().unwrap().strip_prefix("refs/heads/").unwrap();
        assert!(branch.starts_with("A-App-1-2-") && sent(7)["sha"] == "commits", "{branch}");
        let pr = sent(8);
        assert_eq!((&pr["title"], &pr["base"], &pr["head"]), (&json!(title), &json!("master"), &json!(format!("me:{branch}"))));
        assert!(pr["body"].as_str().unwrap().contains("Resolves #5"));
    }

    #[tokio::test]
    async fn a_refused_request_ends_the_submission() {
        let (result, requests) = submit_to_fake_github("/refs").await;
        // The app asks to sign in again because of this number.
        assert_eq!(result.unwrap_err(), "Branch create failed: (HTTP 401)");
        assert!(requests.last().unwrap().0.ends_with("/refs"));
    }

    #[test]
    fn the_setup_program_of_a_release() {
        let pick = |names: &[&str]| {
            let asset = |name: &&str| GitHubReleaseAsset {
                name: name.to_string(),
                browser_download_url: format!("https://github.com/o/r/releases/download/v1/{name}"),
            };
            pick_setup(names.iter().map(asset).collect()).map(|asset| asset.name)
        };
        let names = ["a_1.0_x64_en-US.msi", "a_1.0_arm64-setup.exe", "a_1.0_x64-setup.exe", "a-portable.exe", "a.sha256"];
        assert_eq!(pick(&names).as_deref(), Some("a_1.0_x64-setup.exe"));
        assert_eq!(pick(&["a.sha256", "a.zip"]), None);
    }

    fn items(item_type: &str, names: &[&str]) -> Vec<GitHubContentItem> {
        names.iter().map(|name| GitHubContentItem { name: name.to_string(), item_type: item_type.into() }).collect()
    }

    /// Serves the content of package folders as the GitHub API does, at `/<folder>`.
    async fn serve_folders(folders: &'static [(&'static str, &'static str, &'static str)]) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = [0u8; 4096];
                let length = socket.read(&mut request).await.unwrap();
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default();
                let (status, body) = match folders.iter().find(|(folder, ..)| path == format!("/{folder}")) {
                    Some((_, item_type, name)) => ("200 OK", format!(r#"[{{"type":"{item_type}","name":"{name}"}}]"#)),
                    None => ("403 Forbidden", "{}".to_string()),
                };
                let response = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });
        address
    }

    async fn latest(address: &str, folders: &[&str]) -> Result<String, String> {
        let mut content = items("dir", folders);
        content.extend(items("file", &["9.9"]));
        find_latest_version(address, None, "A.App", &content)
            .await
            .map(|(version, _)| version)
    }

    #[tokio::test]
    async fn the_latest_version_is_not_the_folder_of_another_package() {
        let address = serve_folders(&[
            ("22", "dir", "22.1.0"),
            ("1.9", "file", "A.App.yaml"),
            ("1.10", "file", "a.app.yaml"),
            ("CLI", "dir", "1.200"),
            ("Insiders", "dir", "1.200"),
        ])
        .await;
        assert_eq!(latest(&address, &["1.10", "1.9", "CLI", "Insiders"]).await.unwrap(), "1.10");
        // A package named with a number, A.App.22, is above the versions of this one.
        assert_eq!(latest(&address, &["1.10", "1.9", "22"]).await.unwrap(), "1.10");
        assert_eq!(latest(&address, &["22", "CLI"]).await.unwrap_err(), "No versions found");
        assert_eq!(latest(&address, &[]).await.unwrap_err(), "No versions found");
        // The limit of the API must not make an older version look like the latest.
        assert!(latest(&address, &["1.11", "1.10"]).await.unwrap_err().contains("rate limit"));
    }

    #[test]
    fn a_version_folder_has_the_manifest_of_the_package() {
        assert!(is_version_folder(&items("file", &["A.App.installer.yaml", "A.App.yaml"]), "a.app"));
        assert!(!is_version_folder(&items("file", &["A.App.Beta.yaml"]), "A.App"));
        assert!(!is_version_folder(&items("dir", &["1.0", "A.App.yaml"]), "A.App"));
    }

    const INSTALLER: &str = r#"PackageIdentifier: A.App
PackageVersion: "1.9"
MinimumOSVersion: 10.0.0.0
InstallerSwitches:
  Silent: /quietly
  Log: /log <LOGPATH>
Commands:
- app
FileExtensions:
- "001"
- 7z
ReleaseDate: 2026-11-07
Installers:
- Architecture: x64
  InstallerType: exe
  InstallerUrl: https://e.com/old.exe
  InstallerSha256: 1111
  InstallerSwitches:
    Custom: /custom
  ProductCode: App
- Architecture: x64
  InstallerType: wix
  InstallerUrl: https://e.com/old.msi
  InstallerSha256: 2222
  ProductCode: '{2222}'
  AppsAndFeaturesEntries:
  - DisplayName: App 1.9
    DisplayVersion: 1.9.0.0
    ProductCode: '{2222}'
    UpgradeCode: '{3333}'
  InstallationMetadata:
    DefaultInstallLocation: '%ProgramFiles%\App'
ManifestType: installer
ManifestVersion: 1.28.0
"#;

    const LOCALE: &str = "PackageLocale: en-US
Publisher: A
PackageName: App
License: MIT
ShortDescription: An app
ReleaseNotes: Old notes
ReleaseNotesUrl: https://e.com/old
Documentations:
- DocumentLabel: FAQ
  DocumentUrl: https://e.com/faq
";

    const OTHER_LOCALE: &str = "PackageLocale: zh-CN
PackageUrl: https://e.com/zh
ShortDescription: 软件
ReleaseNotes: Old notes
ReleaseNotesUrl: https://e.com/old
ReleaseDate: 2026-11-07
Documentations:
- DocumentLabel: 常见问题
  DocumentUrl: https://e.com/zh/faq
";

    fn update(installer_yaml: &str, files: &[&str]) -> Vec<YamlFile> {
        let published = [
            ("A.App.installer.yaml", installer_yaml),
            ("A.App.locale.zh-CN.yaml", OTHER_LOCALE),
            ("A.App.locale.en-US.yaml", LOCALE),
            ("A.App.yaml", "PackageIdentifier: A.App\nDefaultLocale: en-US\n"),
        ]
        .map(|(file_name, content)| YamlFile { file_name: file_name.into(), content: content.into() });
        let existing = read_existing_manifest("a.app", "1.9".into(), &published).unwrap();
        assert_eq!(existing.package_identifier, "A.App");
        // The app keeps the manifest as JSON between the steps.
        let existing: ExistingManifest = serde_json::from_str(&serde_json::to_string(&existing).unwrap()).unwrap();
        let options = EntryOptions {
            architecture: "x64".into(),
            installer_type: "exe".into(),
            templates: existing.installer_templates.clone(),
            ..Default::default()
        };
        let mut manifest = manifest_for_update(existing);
        manifest.package_version = "1.10".into();
        for file in files {
            let hash = crate::hash::HashResult::for_test(file, Default::default());
            let entry = build_entry(&format!("https://e.com/{file}"), &hash, &hash.analysis, &options);
            manifest.installers.push(serde_json::from_str(&serde_json::to_string(&entry).unwrap()).unwrap());
        }
        generate_yaml(&serde_json::from_str(&serde_json::to_string(&manifest).unwrap()).unwrap())
    }

    fn content<'a>(files: &'a [YamlFile], end: &str) -> &'a str {
        &files.iter().find(|f| f.file_name.ends_with(end)).unwrap().content
    }

    #[test]
    fn an_update_keeps_the_fields_the_app_does_not_show() {
        let files = update(INSTALLER, &["new.exe", "new.msi"]);
        let yaml = content(&files, ".installer.yaml");
        assert!(yaml.contains("\nCommands:\n- app\nFileExtensions:\n- '001'\n- 7z\nInstallers:\n"), "{yaml}");

        let (exe, msi) = yaml.split_once("new.msi").unwrap();
        assert!(!exe.contains("AppsAndFeaturesEntries") && !exe.contains("InstallationMetadata"), "{yaml}");
        assert!(
            msi.contains(
                "  AppsAndFeaturesEntries:\n  - UpgradeCode: '{3333}'\n  InstallationMetadata:\n    DefaultInstallLocation: '%ProgramFiles%\\App'\n"
            ),
            "{yaml}"
        );
        assert!(content(&files, ".locale.en-US.yaml")
            .contains("\nDocumentations:\n- DocumentLabel: FAQ\n  DocumentUrl: https://e.com/faq\n"));
        assert!(content(&files, ".locale.zh-CN.yaml")
            .contains("\nDocumentations:\n- DocumentLabel: 常见问题\n  DocumentUrl: https://e.com/zh/faq\n"));
    }

    #[test]
    fn an_update_drops_what_belongs_to_the_previous_version() {
        for file in update(INSTALLER, &["new.exe", "new.msi"]) {
            for old in [
                "ReleaseDate", "ReleaseNotes", "ProductCode", "DisplayVersion", "DisplayName", "1111", "2222", "1.9", "old",
            ] {
                assert!(!file.content.contains(old), "{old} in {}:\n{}", file.file_name, file.content);
            }
        }
    }

    #[test]
    fn shared_arguments_are_merged_with_those_of_the_installer() {
        let files = update(INSTALLER, &["new.exe"]);
        let yaml = content(&files, ".installer.yaml");
        assert!(yaml.contains("\nInstallerSwitches:\n  Silent: /quietly\n  Log: /log <LOGPATH>\n"), "{yaml}");
        assert!(yaml.contains("    Silent: /quietly\n") && yaml.contains("    Custom: /custom\n"), "{yaml}");
    }

    #[test]
    fn the_installer_inside_an_archive_is_kept_unless_its_path_has_the_version() {
        let zip = |path: &str| {
            format!(
                "InstallerType: zip\nInstallers:\n- Architecture: x64\n  NestedInstallerType: portable\n  NestedInstallerFiles:\n  - RelativeFilePath: {path}\n    PortableCommandAlias: app\n"
            )
        };
        let files = update(&zip("bin/app.exe"), &["new.zip"]);
        assert!(content(&files, ".installer.yaml").contains(
            "  NestedInstallerType: portable\n  NestedInstallerFiles:\n  - RelativeFilePath: bin/app.exe\n    PortableCommandAlias: app\n"
        ));
        let files = update(&zip("app-1.9/app.exe"), &["new.zip"]);
        assert!(!content(&files, ".installer.yaml").contains("RelativeFilePath"));
    }

    #[test]
    fn a_translation_has_no_empty_fields() {
        let files = update(INSTALLER, &["new.exe"]);
        let yaml = content(&files, ".locale.zh-CN.yaml");
        for key in ["Publisher:", "PackageName:", "License:", "''"] {
            assert!(!yaml.contains(key), "{key}\n{yaml}");
        }
        assert!(yaml.contains("\nPackageUrl: https://e.com/zh\nShortDescription: 软件\n"), "{yaml}");
    }

    /// Needs the network and winget: `cargo test --lib -- --ignored published_packages`.
    /// The manifests are written to `target/published-packages`.
    #[tokio::test]
    #[ignore]
    async fn published_packages_make_valid_updates() {
        let analysis = |tool: &str, scope: Option<&str>| crate::installer_analysis::InstallerAnalysis {
            technology: Some(tool.into()),
            scope: scope.map(Into::into),
            ..Default::default()
        };
        let packages = [
            (
                "7zip.7zip",
                vec![
                    ("7z-x64.exe", analysis("exe", None)),
                    ("7z-x86.exe", analysis("exe", None)),
                    ("7z-arm64.exe", analysis("exe", None)),
                    ("7z-x64.msi", analysis("wix", Some("machine"))),
                    ("7z-x86.msi", analysis("wix", Some("machine"))),
                ],
            ),
            (
                "Microsoft.VisualStudioCode",
                vec![
                    ("VSCodeUserSetup-x64.exe", analysis("inno", Some("user"))),
                    ("VSCodeSetup-x64.exe", analysis("inno", Some("machine"))),
                    ("VSCodeUserSetup-arm64.exe", analysis("inno", Some("user"))),
                ],
            ),
        ];
        for (package_id, installers) in packages {
            let existing = fetch_existing_manifest(package_id, None).await.unwrap();
            println!("{package_id} {}", existing.latest_version);
            let options = EntryOptions { templates: existing.installer_templates.clone(), ..Default::default() };
            let mut manifest = manifest_for_update(existing);
            manifest.package_version = "9999.1".into();
            for (index, (name, analysis)) in installers.into_iter().enumerate() {
                let mut hash = crate::hash::HashResult::for_test(name, analysis);
                hash.sha256 = format!("{index:064}");
                manifest.installers.push(build_entry(&format!("https://e.com/{name}"), &hash, &hash.analysis, &options));
            }

            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/published-packages").join(package_id);
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            for file in generate_yaml(&manifest) {
                std::fs::write(folder.join(file.file_name), file.content).unwrap();
            }
            let result = std::process::Command::new("winget")
                .args(["validate", "--disable-interactivity", "--manifest"])
                .arg(&folder)
                .output()
                .unwrap();
            assert!(result.status.success(), "{package_id}: {}", String::from_utf8_lossy(&result.stdout));
        }
    }
}