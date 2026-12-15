//! UniCreate's updater. It has no window of its own.
//!
//! UniCreate starts it and closes. The updater waits for the app to exit, downloads the
//! new installer from GitHub, runs it silently and starts UniCreate again. When a step
//! fails, it starts UniCreate with `--update-error=<reason>` instead, and the app shows
//! the reason to the user. Every run is logged to `%TEMP%\unicreate-updater\updater.log`.

// A GUI-subsystem program: Windows opens no console window for it.
#![windows_subsystem = "windows"]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Max download size: 2 GB
const MAX_DOWNLOAD_SIZE: u64 = 2 * 1024 * 1024 * 1024;

/// How long UniCreate, and the Chromium helper processes it runs, get to exit.
const APP_EXIT_TIMEOUT: Duration = Duration::from_secs(120);

/// The app is started with this argument after a failed update, and reads it back.
const UPDATE_ERROR_ARG: &str = "--update-error=";

/// Folder for the downloaded installers and the log, under the user's temp folder.
const WORK_DIR_NAME: &str = "unicreate-updater";

#[derive(Debug, Default, PartialEq)]
struct RawArgs {
    url: Option<String>,
    name: Option<String>,
    app: Option<String>,
    pid: Option<u32>,
}

#[derive(Debug, PartialEq)]
struct UpdateArgs {
    url: String,
    /// Sanitized installer file name; its extension decides how the installer is run.
    name: String,
    app: String,
    pid: u32,
}

fn main() {
    let raw = parse_args(std::env::args().skip(1));
    log(&format!("Updater started: {raw:?}"));

    // Only ever start the UniCreate executable again, and only when it was named.
    let app = raw.app.clone().filter(|app| validate_app_path(app).is_ok());

    let error = match raw.validate() {
        Ok(args) => {
            if let Err(error) = wait_for_app_exit(args.pid, Path::new(&args.app)) {
                // UniCreate is still open, so there is nothing to start again.
                log(&format!("Update cancelled: {error}"));
                return;
            }
            update(&args).err()
        }
        Err(error) => Some(error),
    };

    match &error {
        Some(error) => log(&format!("Update failed: {error}")),
        None => log("Update installed."),
    }

    match app {
        Some(app) => relaunch(&app, error.as_deref()),
        None => log("No valid --app path: UniCreate is not started again."),
    }
}

fn update(args: &UpdateArgs) -> Result<(), String> {
    log(&format!("Downloading {} as {}", args.url, args.name));
    let installer = download_installer(&args.url, &args.name)?;
    log(&format!("Running installer {}", installer.display()));
    let result = run_installer(&installer);
    let _ = std::fs::remove_file(&installer);
    result
}

/// `--url <installer URL> --name <file name> --app <UniCreate exe> --pid <UniCreate pid>`
fn parse_args(args: impl IntoIterator<Item = String>) -> RawArgs {
    let mut raw = RawArgs::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--url" => raw.url = args.next(),
            "--name" => raw.name = args.next(),
            "--app" => raw.app = args.next(),
            "--pid" => raw.pid = args.next().and_then(|pid| pid.parse().ok()),
            _ => {}
        }
    }
    raw
}

impl RawArgs {
    fn validate(self) -> Result<UpdateArgs, String> {
        let app = self.app.ok_or("Missing --app argument")?;
        validate_app_path(&app)?;
        let pid = self.pid.ok_or("Missing or invalid --pid argument")?;
        let url = self.url.ok_or("Missing --url argument")?;
        validate_download_url(&url)?;

        let name = self
            .name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| url.rsplit('/').next().unwrap_or_default().to_string());
        let name = sanitize_file_name(&name);
        installer_kind(Path::new(&name))?;

        Ok(UpdateArgs { url, name, app, pid })
    }
}

fn is_trusted_host(host: &str) -> bool {
    host == "github.com"
        || host.ends_with(".github.com")
        || host == "objects.githubusercontent.com"
        || host.ends_with(".githubusercontent.com")
}

fn is_trusted_url(url: &reqwest::Url) -> bool {
    url.scheme() == "https" && is_trusted_host(url.host_str().unwrap_or(""))
}

/// Validate URL: must be HTTPS and from a trusted GitHub domain
fn validate_download_url(url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "Invalid download URL".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Download URL must use HTTPS".to_string());
    }
    if !is_trusted_host(parsed.host_str().unwrap_or("")) {
        return Err("Download URL must point to a GitHub domain".to_string());
    }
    Ok(())
}

/// Sanitize file name: strip to basename, replace dangerous chars
fn sanitize_file_name(name: &str) -> String {
    let basename = Path::new(name)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "update.exe".to_string());
    let sanitized: String = basename
        .chars()
        .map(|ch| match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            _ => ch,
        })
        .collect();
    if sanitized.is_empty() || sanitized.starts_with('.') || sanitized.contains("..") {
        "update.exe".to_string()
    } else {
        sanitized
    }
}

/// Validate that the app path looks like the UniCreate executable
fn validate_app_path(app: &str) -> Result<(), String> {
    let path = Path::new(app);
    let file_name = path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("")
        .to_lowercase();
    // Only allow relaunching the known app executable
    if !file_name.starts_with("unicreate") || !file_name.ends_with(".exe") {
        return Err("Invalid app path: must be a UniCreate executable".to_string());
    }
    // No path traversal
    if app.replace('\\', "/").contains("..") {
        return Err("Invalid app path: path traversal detected".to_string());
    }
    Ok(())
}

#[derive(Debug, PartialEq)]
enum InstallerKind {
    Msi,
    Exe,
}

/// Only .msi and .exe installers are run.
fn installer_kind(path: &Path) -> Result<InstallerKind, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "msi" => Ok(InstallerKind::Msi),
        "exe" => Ok(InstallerKind::Exe),
        _ => Err("Unsupported installer type".to_string()),
    }
}

/// The canonical work folder; downloads are only written to and run from it.
fn work_dir() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(WORK_DIR_NAME);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create temp dir: {}", e))?;
    dir.canonicalize().map_err(|e| format!("Path error: {}", e))
}

fn log(message: &str) {
    use std::io::Write;

    let Ok(dir) = work_dir() else { return };
    let path = dir.join("updater.log");
    // Keep the log small: start it over once it grows past 256 KB.
    let too_big = std::fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false);
    let mut options = std::fs::OpenOptions::new();
    if too_big {
        options.write(true).truncate(true).create(true);
    } else {
        options.append(true).create(true);
    }
    if let Ok(mut file) = options.open(&path) {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{seconds}] {message}");
    }
}

/// Waits for UniCreate to exit: the installer cannot replace files it still has open.
fn wait_for_app_exit(pid: u32, app: &Path) -> Result<(), String> {
    let deadline = Instant::now() + APP_EXIT_TIMEOUT;
    while is_process_running(pid) {
        if Instant::now() >= deadline {
            return Err(format!("UniCreate (process {pid}) did not close"));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    // Chromium's helper processes (renderer, GPU, ...) run from the app's executable and
    // can outlive the main process for a moment.
    while let Some(other) = process_running_from(app) {
        if Instant::now() >= deadline {
            return Err(format!("UniCreate is still running (process {other})"));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

#[cfg(windows)]
fn is_process_running(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut exit_code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut exit_code);
        CloseHandle(handle);
        ok != 0 && exit_code == STILL_ACTIVE as u32
    }
}

#[cfg(not(windows))]
fn is_process_running(pid: u32) -> bool {
    Path::new(&format!("/proc/{}", pid)).exists()
}

/// A process other than this one whose executable is `exe`.
#[cfg(windows)]
fn process_running_from(exe: &Path) -> Option<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let wanted = normalize_path(&std::path::absolute(exe).ok()?.to_string_lossy());
    let wanted_name = exe.file_name()?.to_string_lossy().to_lowercase();
    let own_pid = std::process::id();

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        let mut found = None;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
            if entry.th32ProcessID != own_pid
                && name == wanted_name
                && process_image(entry.th32ProcessID).map(|image| normalize_path(&image))
                    == Some(wanted.clone())
            {
                found = Some(entry.th32ProcessID);
                break;
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
}

#[cfg(not(windows))]
fn process_running_from(_exe: &Path) -> Option<u32> {
    None
}

/// Full path of a process's executable, if this process may query it.
#[cfg(windows)]
fn process_image(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buffer = vec![0u16; 32 * 1024];
        let mut size = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut size);
        CloseHandle(handle);
        (ok != 0).then(|| String::from_utf16_lossy(&buffer[..size as usize]))
    }
}

fn normalize_path(path: &str) -> String {
    path.strip_prefix(r"\\?\")
        .unwrap_or(path)
        .replace('/', "\\")
        .to_lowercase()
}

fn download_installer(url: &str, name: &str) -> Result<PathBuf, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Cannot start the download: {}", e))?
        .block_on(download(url, name))
}

async fn download(url: &str, name: &str) -> Result<PathBuf, String> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;

    // Re-validate before downloading (defense in depth)
    validate_download_url(url)?;
    installer_kind(Path::new(name))?;

    let client = reqwest::Client::builder()
        .user_agent("UniCreate-Updater/1.1")
        .connect_timeout(Duration::from_secs(30))
        // No limit on the whole transfer, since installers that bundle Chromium are large:
        // give up only when the connection stalls.
        .read_timeout(Duration::from_secs(60))
        // Every hop must stay on HTTPS GitHub hosts, not only the last one.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                attempt.error("Too many redirects")
            } else if is_trusted_url(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("Redirect to an untrusted URL is not allowed")
            }
        }))
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {}", e))?;

    if !is_trusted_url(response.url()) {
        return Err("Redirect to untrusted domain is not allowed".to_string());
    }
    if !response.status().is_success() {
        return Err(format!("Download returned status {}", response.status()));
    }
    if response.content_length().is_some_and(|size| size > MAX_DOWNLOAD_SIZE) {
        return Err("Download too large (max 2 GB)".to_string());
    }

    let dir = work_dir()?;
    let dest = dir.join(sanitize_file_name(name));
    if !dest.starts_with(&dir) {
        return Err("Path traversal detected".to_string());
    }

    let mut file = tokio::fs::File::create(&dest)
        .await
        .map_err(|e| format!("Cannot create file: {}", e))?;

    let written: Result<u64, String> = async {
        let mut stream = response.bytes_stream();
        let mut downloaded: u64 = 0;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("Download stream error: {}", e))?;
            downloaded += chunk.len() as u64;
            if downloaded > MAX_DOWNLOAD_SIZE {
                return Err("Download too large (max 2 GB)".to_string());
            }
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("Write error: {}", e))?;
        }
        file.flush().await.map_err(|e| format!("Flush error: {}", e))?;
        Ok(downloaded)
    }
    .await;
    drop(file);

    match written {
        Ok(size) => {
            log(&format!("Downloaded {size} bytes."));
            Ok(dest)
        }
        Err(error) => {
            // Do not leave a partial installer behind.
            let _ = tokio::fs::remove_file(&dest).await;
            Err(error)
        }
    }
}

fn run_installer(path: &Path) -> Result<(), String> {
    // Validate installer is in our temp directory
    let dir = work_dir()?;
    let canonical = path.canonicalize().map_err(|e| format!("Path error: {}", e))?;
    if !canonical.starts_with(&dir) {
        return Err("Installer path outside temp directory".to_string());
    }

    let kind = installer_kind(path)?;
    check_installer_format(&canonical, &kind)?;
    let status = spawn_installer(&canonical, &kind)
        .map_err(|e| format!("Failed to run installer: {}", e))?
        .wait()
        .map_err(|e| format!("Installer error: {}", e))?;
    log(&format!("Installer exited with {status}"));

    // 3010: MSI installed, and Windows asks for a restart (`/norestart` keeps it from
    // restarting on its own).
    let installed = status.success() || (kind == InstallerKind::Msi && status.code() == Some(3010));
    if !installed {
        return Err(match status.code() {
            Some(code) => format!("Installer exited with code {code}"),
            None => "Installer was terminated".to_string(),
        });
    }
    Ok(())
}

/// Checks that the download is what its extension says. Windows answers an `.exe` that is
/// not a Windows program with a message box ("Unsupported 16-bit application"), which
/// would leave this windowless updater waiting on a dialog.
fn check_installer_format(path: &Path, kind: &InstallerKind) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom};

    const MSI_SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    let invalid = || match kind {
        InstallerKind::Msi => "The downloaded file is not an MSI package".to_string(),
        InstallerKind::Exe => "The downloaded file is not a Windows program".to_string(),
    };

    let mut file = std::fs::File::open(path).map_err(|e| format!("Cannot read installer: {}", e))?;
    let mut header = [0u8; 64];
    file.read_exact(&mut header).map_err(|_| invalid())?;
    let valid = match kind {
        InstallerKind::Msi => header[..8] == MSI_SIGNATURE,
        // An MZ header pointing (at 0x3C) to a "PE\0\0" header.
        InstallerKind::Exe => {
            let pe_offset = u32::from_le_bytes([header[60], header[61], header[62], header[63]]);
            let mut signature = [0u8; 4];
            header.starts_with(b"MZ")
                && file.seek(SeekFrom::Start(pe_offset.into())).is_ok()
                && file.read_exact(&mut signature).is_ok()
                && signature == *b"PE\0\0"
        }
    };
    if valid {
        Ok(())
    } else {
        Err(invalid())
    }
}

#[cfg(windows)]
fn spawn_installer(path: &Path, kind: &InstallerKind) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    // `canonicalize` gives a `\\?\` path; hand the installers the plain form.
    let path = path.to_string_lossy();
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    match kind {
        InstallerKind::Msi => std::process::Command::new("msiexec.exe")
            .args(["/i", path, "/qn", "/norestart"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn(),
        InstallerKind::Exe => std::process::Command::new(path)
            .arg("/S")
            .creation_flags(CREATE_NO_WINDOW)
            .spawn(),
    }
}

#[cfg(not(windows))]
fn spawn_installer(_path: &Path, _kind: &InstallerKind) -> std::io::Result<std::process::Child> {
    Err(std::io::Error::other("Installing updates is only supported on Windows"))
}

/// Starts UniCreate again; after a failed update, with the reason for the app to show.
fn relaunch(app: &str, error: Option<&str>) {
    // Re-validate app path before execution (defense in depth)
    if let Err(e) = validate_app_path(app) {
        log(&e);
        return;
    }
    let app_path = Path::new(app);
    if !app_path.exists() {
        log(&format!("UniCreate not found at {app}: not started again."));
        return;
    }

    // Let the installer's last file operations settle.
    std::thread::sleep(Duration::from_millis(500));

    let mut command = std::process::Command::new(app_path);
    if let Some(error) = error {
        command.arg(update_error_arg(error));
    }
    match command.spawn() {
        Ok(child) => log(&format!("Started UniCreate (process {}).", child.id())),
        Err(e) => log(&format!("Failed to relaunch: {}", e)),
    }
}

/// `--update-error=<reason>`, on one line and short enough for a notification.
fn update_error_arg(error: &str) -> String {
    let reason: String = error
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(300)
        .collect();
    format!("{UPDATE_ERROR_ARG}{}", reason.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> RawArgs {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    const URL: &str = "https://github.com/drrakendu78/UniCreate/releases/download/v1.1.0/UniCreate_1.1.0_x64-setup.exe";
    const APP: &str = r"C:\Users\me\AppData\Local\UniCreate\unicreate.exe";

    #[test]
    fn parses_the_arguments_the_app_passes() {
        let parsed = args(&["--url", URL, "--name", "UniCreate_1.1.0_x64_en-US.msi", "--app", APP, "--pid", "42"])
            .validate()
            .unwrap();
        assert_eq!(
            parsed,
            UpdateArgs {
                url: URL.to_string(),
                name: "UniCreate_1.1.0_x64_en-US.msi".to_string(),
                app: APP.to_string(),
                pid: 42,
            }
        );
    }

    #[test]
    fn falls_back_to_the_url_file_name() {
        let parsed = args(&["--url", URL, "--app", APP, "--pid", "1"]).validate().unwrap();
        assert_eq!(parsed.name, "UniCreate_1.1.0_x64-setup.exe");
    }

    #[test]
    fn rejects_bad_arguments() {
        assert!(args(&["--url", URL, "--app", APP]).validate().is_err(), "missing pid");
        assert!(args(&["--url", "http://github.com/a.exe", "--app", APP, "--pid", "1"]).validate().is_err());
        assert!(args(&["--url", "https://example.com/a.exe", "--app", APP, "--pid", "1"]).validate().is_err());
        assert!(args(&["--url", URL, "--app", r"C:\Windows\cmd.exe", "--pid", "1"]).validate().is_err());
        assert!(args(&["--url", URL, "--app", r"C:\x\..\unicreate.exe", "--pid", "1"]).validate().is_err());
        assert!(args(&["--url", URL, "--name", "notes.txt", "--app", APP, "--pid", "1"]).validate().is_err());
    }

    #[test]
    fn trusts_only_https_github_hosts() {
        for ok in ["https://github.com/a", "https://objects.githubusercontent.com/a", "https://release-assets.githubusercontent.com/a"] {
            assert!(is_trusted_url(&reqwest::Url::parse(ok).unwrap()), "{ok}");
        }
        for bad in ["http://github.com/a", "https://github.com.evil.example/a", "https://notgithub.com/a"] {
            assert!(!is_trusted_url(&reqwest::Url::parse(bad).unwrap()), "{bad}");
        }
    }

    #[test]
    fn sanitizes_file_names() {
        assert_eq!(sanitize_file_name(r"..\..\evil.exe"), "evil.exe");
        assert_eq!(sanitize_file_name("a*b?.msi"), "a_b_.msi");
        assert_eq!(sanitize_file_name(".hidden.exe"), "update.exe");
        assert_eq!(sanitize_file_name(""), "update.exe");
    }

    #[test]
    fn update_error_arg_is_one_short_line() {
        assert_eq!(update_error_arg("Download failed:\r\nstatus 404 "), "--update-error=Download failed:  status 404");
        assert!(update_error_arg(&"x".repeat(1000)).len() <= UPDATE_ERROR_ARG.len() + 300);
    }

    #[test]
    fn checks_installer_formats() {
        let dir = std::env::temp_dir().join(format!("unicreate-updater-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };

        // This test binary is itself a Windows program.
        let this_exe = std::env::current_exe().unwrap();
        assert!(check_installer_format(&this_exe, &InstallerKind::Exe).is_ok());

        let mut msi = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
        msi.resize(512, 0);
        assert!(check_installer_format(&write("ok.msi", &msi), &InstallerKind::Msi).is_ok());

        let font = write("font.exe", b"\x00\x01\x00\x00 not a program, just some font bytes ........................");
        assert!(check_installer_format(&font, &InstallerKind::Exe).is_err());
        assert!(check_installer_format(&font, &InstallerKind::Msi).is_err());
        let mut dos = b"MZ".to_vec();
        dos.resize(128, 0);
        assert!(check_installer_format(&write("dos.exe", &dos), &InstallerKind::Exe).is_err(), "MZ without PE");
        assert!(check_installer_format(&write("short.exe", b"MZ"), &InstallerKind::Exe).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalizes_paths_for_comparison() {
        assert_eq!(normalize_path(r"\\?\C:\Users\Me\UniCreate.exe"), normalize_path("C:/Users/me/unicreate.exe"));
    }
}
