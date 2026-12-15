mod carried_fields;
mod edit_menu;
mod github;
mod hash;
mod history;
mod installer_analysis;
mod installer_entry;
mod language;
mod latest_url;
mod manifest_edit;
mod package_search;
mod submission;
mod winget_version;
mod yaml_diff;
mod yaml_generator;

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use installer_entry::EntryOptions;
use serde::Serialize;
use yaml_generator::{InstallerEntry, LocaleData, ManifestData, YamlFile};

/// Runs slow file work off the main thread, which also handles the window.
async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| format!("Task failed: {}", e))?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AnalyzedInstaller {
    entry: InstallerEntry,
    /// About the repository, when the download comes from GitHub.
    metadata: Option<github::RepoMetadata>,
}

/// "Analyze & Add": downloads the installer, works out what it is and builds its entry, with
/// the scope and the arguments for an unattended installation without a restart.
#[tauri::command]
async fn analyze_installer(
    url: String,
    options: EntryOptions,
    token: Option<String>,
) -> Result<AnalyzedInstaller, String> {
    let nested_path = Some(options.nested_relative_file_path.trim().to_string()).filter(|p| !p.is_empty());
    let download = hash::open(&url).await?;
    // For a "latest version" URL, the one it leads to: the details belong to the same version
    // as the file, even when a new one comes out meanwhile.
    let installer_url = download.url.clone();
    let metadata = async {
        for url in [Some(&installer_url.url), installer_url.original.as_ref()].into_iter().flatten() {
            if url.contains("github.com/") {
                if let Ok(metadata) = github::fetch_repo_metadata(url, token.as_deref()).await {
                    return Some(metadata);
                }
            }
        }
        None
    };
    let (file, metadata) = tokio::join!(download.read(nested_path), metadata);
    let (file, nested) = file?;
    let mut entry = installer_entry::build_entry(&url, &file, nested.as_ref().unwrap_or(&file.analysis), &options);
    installer_url.apply_to(&mut entry);
    Ok(AnalyzedInstaller { entry, metadata })
}

/// For the form, while the URL is entered.
#[tauri::command]
fn kind_in_url(url: String) -> hash::InstallerKind {
    hash::kind_in_url(&url)
}

/// Downloads the installer again and takes over its hash. The rest of the entry stays.
#[tauri::command]
async fn refresh_installer(mut entry: InstallerEntry) -> Result<InstallerEntry, String> {
    let download = hash::open(&entry.installer_url).await?;
    let installer_url = download.url.clone();
    let (file, _) = download.read(None).await?;
    entry.installer_sha256 = file.sha256;
    entry.signature_sha256 = file.signature_sha256;
    installer_url.apply_to(&mut entry);
    Ok(entry)
}

/// Before the submission: the "latest version" URLs that now lead to another file.
#[tauri::command]
async fn find_changed_installers(yaml_files: Vec<YamlFile>) -> Result<Vec<hash::OutdatedUrl>, String> {
    hash::changed_urls(&yaml_files).await
}

#[tauri::command]
async fn hash_local_file(path: String) -> Result<hash::HashResult, String> {
    run_blocking(move || hash::hash_local_file(&path)).await
}

/// Like `analyze_installer`, for a file that `hash_local_file` has read.
#[tauri::command]
async fn build_local_installer(
    url: String,
    file: hash::HashResult,
    options: EntryOptions,
) -> Result<InstallerEntry, String> {
    let installer_url = hash::url_for_local_file(&url, file.file_size).await?;
    run_blocking(move || {
        let nested = match (&file.file_path, options.nested_relative_file_path.trim()) {
            (Some(path), inside) if !inside.is_empty() => hash::analyze_nested(path.as_ref(), inside),
            _ => None,
        };
        let mut entry = installer_entry::build_entry(&url, &file, nested.as_ref().unwrap_or(&file.analysis), &options);
        installer_url.apply_to(&mut entry);
        Ok(entry)
    })
    .await
}

#[tauri::command]
fn set_installer_scope(mut entry: InstallerEntry, scope: Option<String>) -> InstallerEntry {
    installer_entry::set_scope(&mut entry, scope.as_deref());
    entry
}

#[tauri::command]
fn check_manifest(manifest: ManifestData) -> manifest_edit::ManifestCheck {
    manifest_edit::check_manifest(&manifest)
}

#[tauri::command]
fn apply_repo_metadata(
    mut manifest: ManifestData,
    metadata: github::RepoMetadata,
    is_update: bool,
    repo_mappings: String,
) -> ManifestData {
    manifest_edit::apply_repo_metadata(&mut manifest, &metadata, is_update, &repo_mappings);
    manifest
}

#[tauri::command]
fn manifest_for_update(existing: github::ExistingManifest) -> ManifestData {
    manifest_edit::manifest_for_update(existing)
}

#[tauri::command]
fn find_github_repo(locale: LocaleData) -> Option<manifest_edit::GitHubRepoName> {
    manifest_edit::find_github_repo(&locale)
}

/// The packages for an identifier or a URL that the user typed.
#[tauri::command]
async fn find_packages(query: String, token: Option<String>) -> Result<Vec<String>, String> {
    package_search::find_packages(&query, token.as_deref()).await
}

#[tauri::command]
fn generate_yaml(manifest: ManifestData) -> Vec<YamlFile> {
    yaml_generator::generate_yaml(&manifest)
}

#[tauri::command(async)]
fn diff_yaml(published: Vec<YamlFile>, file: YamlFile) -> yaml_diff::YamlDiff {
    yaml_diff::diff_with_published(&published, &file)
}

#[tauri::command]
fn merge_history(
    history: history::UserHistory,
    recovered: Vec<history::SubmissionEntry>,
    max_items: usize,
) -> history::UserHistory {
    history::merge(history, recovered, max_items)
}

/// Writes the manifest below a folder, where winget-pkgs has it, and returns that place.
fn write_manifest(base: PathBuf, files: &[YamlFile], package_id: &str, version: &str) -> Result<PathBuf, String> {
    github::validate_package_id(package_id)?;
    github::validate_version(version)?;
    let mut folder = base;
    folder.extend(github::package_path(package_id).split('/').chain([version]));
    std::fs::create_dir_all(&folder).map_err(|e| format!("Cannot create directory: {}", e))?;
    submission::write_files(&folder, files)?;
    Ok(folder)
}

fn show_folder(folder: &Path) -> Result<(), String> {
    Command::new("explorer").arg(folder).spawn().map(drop).map_err(|e| format!("Cannot open folder: {}", e))
}

#[tauri::command(async)]
fn save_yaml_files(files: Vec<YamlFile>, package_id: String, version: String) -> Result<(), String> {
    let desktop = dirs::desktop_dir().ok_or("Cannot find desktop directory")?;
    show_folder(&write_manifest(desktop.join("winget-manifests"), &files, &package_id, &version)?)
}

#[tauri::command]
async fn fetch_existing_manifest(package_id: String, token: Option<String>) -> Result<github::ExistingManifest, String> {
    github::fetch_existing_manifest(&package_id, token.as_deref()).await
}

#[tauri::command]
async fn fetch_existing_yaml_files(package_id: String, version: String, token: Option<String>) -> Result<Vec<YamlFile>, String> {
    github::fetch_existing_yaml_files(&package_id, &version, token.as_deref()).await
}

#[tauri::command]
async fn fetch_repo_metadata(url: String, token: Option<String>) -> Result<github::RepoMetadata, String> {
    github::fetch_repo_metadata(&url, token.as_deref()).await
}

#[tauri::command]
async fn check_package_exists(package_id: String, token: Option<String>) -> Result<bool, String> {
    github::check_package_exists(&package_id, token.as_deref()).await
}

#[tauri::command]
async fn check_app_update() -> Result<github::AppUpdateInfo, String> {
    github::check_app_update().await
}

#[tauri::command]
fn start_silent_update(download_url: String, file_name: String) -> Result<(), String> {
    github::start_silent_update(&download_url, &file_name)
}

/// Why the last update failed, when the updater started the app again after a failure
/// (it passes `--update-error=<reason>`). Given out once, so a reloaded page does not
/// report it again.
#[tauri::command]
fn take_update_error() -> Option<String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static TAKEN: AtomicBool = AtomicBool::new(false);
    if TAKEN.swap(true, Ordering::SeqCst) {
        return None;
    }
    std::env::args()
        .find_map(|arg| arg.strip_prefix("--update-error=").map(|reason| reason.trim().to_string()))
        .filter(|reason| !reason.is_empty())
}

#[tauri::command]
fn is_running_as_admin() -> bool {
    is_elevated::is_elevated()
}

#[tauri::command]
async fn restart_as_admin(app_handle: tauri::AppHandle) -> Result<(), String> {
    let app = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = app.to_string_lossy();
    if app.contains("WindowsApps") {
        return Err("Microsoft Store apps cannot be elevated to administrator.".to_string());
    }
    let script = format!("Start-Process -FilePath '{}' -Verb RunAs", app.replace('\'', "''"));
    Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        .creation_flags(submission::CREATE_NO_WINDOW)
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .spawn()
        .map_err(|e| format!("Failed to restart as administrator: {}. Try running the app as admin manually.", e))?;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    app_handle.exit(0);
    Ok(())
}

#[tauri::command]
async fn start_device_flow() -> Result<github::DeviceFlowStart, String> {
    github::start_device_flow().await
}

#[tauri::command]
async fn poll_device_flow(device_code: String) -> Result<String, String> {
    github::poll_device_flow(&device_code).await
}

#[tauri::command]
async fn authenticate_github(token: String) -> Result<github::GitHubUser, String> {
    github::authenticate_github(&token).await
}

#[tauri::command]
async fn fetch_user_repos(token: String, limit: u32) -> Result<Vec<github::UserRepoInfo>, String> {
    github::fetch_user_repos(&token, limit).await
}

#[tauri::command]
async fn fetch_repo_releases(owner: String, repo: String, count: u32) -> Result<Vec<github::RepoReleaseInfo>, String> {
    github::fetch_repo_releases(&owner, &repo, count).await
}

#[tauri::command]
async fn fetch_unicreate_recent_prs(token: String, limit: u32) -> Result<Vec<history::SubmissionEntry>, String> {
    let prs = github::fetch_unicreate_recent_prs(&token, limit).await?;
    Ok(prs.into_iter().map(Into::into).collect())
}

#[tauri::command]
async fn fetch_recent_package_ids(token: String, limit: u32) -> Result<Vec<String>, String> {
    let prs = github::fetch_unicreate_recent_prs(&token, limit).await?;
    Ok(history::package_ids(&prs))
}

#[tauri::command]
async fn fetch_pr_statuses(
    pr_urls: Vec<String>,
    token: Option<String>,
) -> Result<Vec<github::PrLiveStatus>, String> {
    Ok(github::fetch_pr_statuses(&pr_urls, token.as_deref()).await)
}

#[tauri::command]
async fn submit_manifest(
    token: String,
    yaml_files: Vec<YamlFile>,
    package_id: String,
    version: String,
    is_update: bool,
    confirmations: submission::Confirmations,
) -> Result<String, String> {
    github::submit_manifest(&token, &yaml_files, &package_id, &version, is_update, &confirmations).await
}

#[tauri::command]
async fn validate_manifest(yaml_files: Vec<YamlFile>) -> Result<submission::Validation, String> {
    submission::validate(&yaml_files).await
}

/// Installs the package on this computer with winget, as the user asked for.
#[tauri::command]
async fn test_manifest_install(yaml_files: Vec<YamlFile>) -> Result<(), String> {
    submission::test_install(&yaml_files).await
}

#[tauri::command]
async fn find_open_pull_requests(
    package_id: String,
    version: String,
    token: Option<String>,
) -> Result<Vec<github::PullRequest>, String> {
    github::find_open_pull_requests(&package_id, &version, token.as_deref()).await
}

/// Where the operating system keeps the session.
fn saved_token() -> Result<keyring::Entry, String> {
    keyring::Entry::new("unicreate", "github-token").map_err(|e| format!("Keyring error: {}", e))
}

#[tauri::command]
fn store_github_token(token: String) -> Result<(), String> {
    saved_token()?.set_password(&token).map_err(|e| format!("Cannot store token: {}", e))
}

#[tauri::command]
fn get_github_token() -> Result<Option<String>, String> {
    match saved_token()?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(format!("Cannot get token: {}", e)),
    }
}

#[tauri::command]
fn clear_github_token() -> Result<(), String> {
    match saved_token()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Cannot clear token: {}", e)),
    }
}

#[tauri::command]
fn set_proxy(url: String) {
    github::set_proxy_url(&url);
}

fn log_folder() -> Result<PathBuf, String> {
    let folder = dirs::data_local_dir().ok_or("Cannot find local data directory")?.join("UniCreate");
    std::fs::create_dir_all(&folder).map_err(|e| format!("Cannot create log directory: {}", e))?;
    Ok(folder)
}

#[tauri::command]
fn write_audit_log(entry: String) -> Result<(), String> {
    // One line each: an entry must not look like several.
    let entry = entry.replace('\n', " ").replace('\r', "");
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_folder()?.join("audit.log"))
        .and_then(|mut file| writeln!(file, "{entry}"))
        .map_err(|e| format!("Cannot write audit log: {}", e))
}

#[tauri::command]
fn open_audit_log_folder() -> Result<(), String> {
    show_folder(&log_folder()?)
}

/// Settings an administrator can impose with `unicreate.policy.json` next to the program.
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct PolicyConfig {
    never_save_session: Option<bool>,
    ephemeral_timeout_minutes: Option<u64>,
    proxy_url: Option<String>,
    auto_check_updates: Option<bool>,
    language: Option<String>,
}

/// Values that are missing, of the wrong type or not allowed are ignored.
fn parse_policy(json: &str) -> Option<PolicyConfig> {
    let policy: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = |key: &str| policy[key].as_str().map(str::to_string);
    Some(PolicyConfig {
        // These two can only be made stricter.
        never_save_session: policy["neverSaveSession"].as_bool().filter(|on| *on),
        auto_check_updates: policy["autoCheckUpdates"].as_bool().filter(|on| !*on),
        ephemeral_timeout_minutes: policy["ephemeralTimeoutMinutes"]
            .as_u64()
            .filter(|minutes| [5, 10, 15, 30].contains(minutes)),
        proxy_url: text("proxyUrl"),
        language: text("language").filter(|language| language::LANGUAGES.contains(&language.as_str())),
    })
}

#[tauri::command]
fn read_policy_config() -> Option<PolicyConfig> {
    let file = std::env::current_exe().ok()?.with_file_name("unicreate.policy.json");
    parse_policy(&std::fs::read_to_string(file).ok()?)
}

/// The embedded Chromium (CEF) runtime the app's window renders with, in place of
/// the system WebView2.
fn cef_runtime() -> tauri_runtime_cef::Cef {
    // Chromium relaunches itself without admin rights when started elevated. The update
    // flow restarts the app as admin on purpose (see `restart_as_admin`) so it can run
    // the installer, so keep the elevation the app was started with, as WebView2 did.
    let cef = tauri_runtime_cef::Cef::default()
        .command_line_arg("--do-not-de-elevate", None::<String>)
        // The fields hold identifiers, URLs and arguments. It would also download a dictionary.
        .spell_checking(false);

    // Chromium's profile lives in `{user cache}/{identifier}/cef` by default. Keep its
    // log there as well: CEF otherwise writes `debug.log` next to the executable,
    // inside the install directory.
    let log_dir = dirs::cache_dir().map(|cache| cache.join("com.drrakendu78.unicreate").join("cef"));

    // Development builds only, for automated UI testing. Release builds never read these.
    #[cfg(debug_assertions)]
    let (cef, log_dir) = {
        let (mut cef, mut log_dir) = (cef, log_dir);
        // A separate Chromium profile, so test runs leave the real one untouched.
        if let Some(dir) = std::env::var_os("UNICREATE_CEF_CACHE_DIR").filter(|d| !d.is_empty()) {
            let dir = std::path::PathBuf::from(dir);
            cef = cef.root_cache_path(&dir);
            log_dir = Some(dir);
        }
        // The Chrome DevTools Protocol on the named port. Anything that can reach the
        // port can drive the app.
        if let Some(port) = std::env::var("UNICREATE_CEF_REMOTE_DEBUGGING_PORT")
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
        {
            cef = cef.remote_debugging(tauri_runtime_cef::RemoteDebugging::Port {
                port,
                allowed_origins: Vec::new(),
            });
        }
        (cef, log_dir)
    };

    match log_dir {
        Some(dir) => cef.log_file(dir.join("cef.log")),
        None => cef,
    }
}

pub fn run() {
    tauri::Builder::default()
        .runtime(cef_runtime())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            analyze_installer,
            kind_in_url,
            refresh_installer,
            find_changed_installers,
            hash_local_file,
            build_local_installer,
            set_installer_scope,
            check_manifest,
            apply_repo_metadata,
            manifest_for_update,
            find_github_repo,
            find_packages,
            edit_menu::edit,
            generate_yaml,
            diff_yaml,
            merge_history,
            save_yaml_files,
            fetch_existing_manifest,
            fetch_existing_yaml_files,
            fetch_repo_metadata,
            check_package_exists,
            check_app_update,
            start_silent_update,
            take_update_error,
            is_running_as_admin,
            restart_as_admin,
            start_device_flow,
            poll_device_flow,
            authenticate_github,
            fetch_user_repos,
            fetch_repo_releases,
            fetch_unicreate_recent_prs,
            fetch_recent_package_ids,
            fetch_pr_statuses,
            submit_manifest,
            validate_manifest,
            test_manifest_install,
            find_open_pull_requests,
            store_github_token,
            get_github_token,
            clear_github_token,
            set_proxy,
            write_audit_log,
            open_audit_log_folder,
            read_policy_config,
            language::system_language,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_is_saved_where_winget_pkgs_has_it() {
        let base = hash::temp_path();
        let file = |name: &str| YamlFile { file_name: name.into(), content: "A: 1\n".into() };
        let save = |name: &str, id: &str, version: &str| write_manifest(base.clone(), &[file(name)], id, version);

        let folder = save("A.B.C.yaml", "A.B.C", "1.0").unwrap();
        assert_eq!(folder, base.join(r"a\A\B\C\1.0"));
        assert!(!folder.to_string_lossy().contains('/'), "Explorer does not open such a path");
        assert_eq!(std::fs::read_to_string(folder.join("A.B.C.yaml")).unwrap(), "A: 1\n");
        // Again, over the existing files.
        assert!(save("A.B.C.yaml", "A.B.C", "1.0").is_ok());
        for (name, id, version) in
            [(r"..\a.yaml", "A.B", "1"), ("a.exe", "A.B", "1"), ("a.yaml", "A..B", "1"), ("a.yaml", "A.B", r"..\1")]
        {
            assert!(save(name, id, version).is_err(), "{name} {id} {version}");
        }
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn policy_values_are_checked() {
        let policy = parse_policy(
            r#"{"neverSaveSession": false, "ephemeralTimeoutMinutes": 7, "proxyUrl": 1,
                "autoCheckUpdates": false, "language": "ja", "other": null}"#,
        );
        let expected = PolicyConfig {
            auto_check_updates: Some(false),
            language: Some("ja".to_string()),
            ..Default::default()
        };
        assert_eq!(policy, Some(expected));
        assert_eq!(parse_policy("not json"), None);
        assert_eq!(parse_policy("[]"), Some(PolicyConfig::default()));
    }
}
