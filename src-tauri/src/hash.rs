use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use crate::installer_analysis::{analyze_file, InstallerAnalysis};
use crate::latest_url::{self, InstallerUrl};

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HashResult {
    pub sha256: String,
    pub file_size: u64,
    pub file_name: String,
    pub detected_type: Option<String>,
    pub detected_arch: Option<String>,
    pub signature_sha256: Option<String>,
    /// What the content of the file says.
    #[serde(default)]
    pub analysis: InstallerAnalysis,
    /// Where the file is, for a local one.
    #[serde(default)]
    pub file_path: Option<String>,
}

#[cfg(test)]
impl HashResult {
    pub fn for_test(file_name: &str, analysis: InstallerAnalysis) -> Self {
        Self {
            sha256: "0".repeat(64),
            file_size: 1,
            file_name: file_name.to_string(),
            detected_type: detect_installer_type(file_name),
            detected_arch: detect_architecture(file_name),
            signature_sha256: None,
            analysis,
            file_path: None,
        }
    }
}

/// A new name in the temp folder.
pub fn temp_path() -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("unicreate_{}_{time}_{count}.tmp", std::process::id()))
}

/// A file in the temp folder, deleted when it goes out of scope.
struct TempFile(PathBuf);

impl TempFile {
    fn create() -> Result<(Self, std::fs::File), String> {
        let path = temp_path();
        let file = std::fs::File::create_new(&path).map_err(|e| format!("Temp file error: {}", e))?;
        Ok((Self(path), file))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn detect_installer_type(filename: &str) -> Option<String> {
    let name = filename.to_lowercase();
    let is = |extensions: &[&str]| extensions.iter().any(|extension| name.ends_with(extension));
    let kind = if is(&[".msi"]) {
        "msi"
    } else if is(&[".msix", ".msixbundle", ".appx", ".appxbundle"]) {
        "msix"
    } else if is(&[".exe"]) {
        if name.contains("portable") { "portable" } else { "exe" }
    } else if is(&[".zip"]) {
        "zip"
    } else if is(&[".ttf", ".otf", ".ttc"]) {
        "font"
    } else {
        return None;
    };
    Some(kind.to_string())
}

pub fn detect_architecture(filename: &str) -> Option<String> {
    let name = filename.to_lowercase();
    // Only as a word: a program may be named Alarm or Charm.
    let is_arm = |word: &str| matches!(word, "arm" | "arm32" | "armhf") || word.starts_with("armv");
    [
        ("arm64", &["arm64", "aarch64"][..]),
        ("x64", &["x64", "amd64", "win64", "x86_64", "x86-64"]),
        ("x86", &["x86", "win32", "ia32", "i686", "i386"]),
    ]
    .into_iter()
    .find(|(_, names)| names.iter().any(|other| name.contains(other)))
    .map(|(architecture, _)| architecture)
    .or_else(|| name.split(|c: char| !c.is_ascii_alphanumeric()).any(is_arm).then_some("arm"))
    .map(str::to_string)
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallerKind {
    pub installer_type: Option<String>,
    pub architecture: Option<String>,
}

/// What a URL says about the installer behind it. The server is not asked.
pub fn kind_in_url(url: &str) -> InstallerKind {
    let Some((url, name)) = reqwest::Url::parse(url).ok().and_then(|url| {
        let name = installer_name(&url)?;
        Some((url, name))
    }) else {
        return InstallerKind::default();
    };
    InstallerKind {
        installer_type: detect_installer_type(&name),
        architecture: detect_architecture(&name).or_else(|| latest_url::architecture(&url).map(str::to_string)),
    }
}

/// The SHA-256 and the size of what is read.
fn hash(content: impl Read) -> std::io::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let size = std::io::copy(&mut BufReader::with_capacity(1 << 16, content), &mut hasher)?;
    Ok((format!("{:X}", hasher.finalize()), size))
}

fn extract_msix_signature_hash(file_path: &Path) -> Option<String> {
    let file = std::fs::File::open(file_path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let (hash, _) = hash(archive.by_name("AppxSignature.p7x").ok()?).ok()?;
    Some(hash)
}

/// Max download size: 2 GB
const MAX_DOWNLOAD_SIZE: u64 = 2 * 1024 * 1024 * 1024;

fn is_private_host(host: &str) -> bool {
    let is_private = |ip: Ipv4Addr| ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified();
    match host.trim_matches(['[', ']']).parse() {
        Ok(IpAddr::V4(ip)) => is_private(ip),
        Ok(IpAddr::V6(ip)) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.to_ipv4_mapped().is_some_and(is_private)
        }
        Err(_) => host == "localhost" || host.ends_with(".local") || host.ends_with(".internal"),
    }
}

/// Reads the installer inside an archive. `relative_path` is its RelativeFilePath.
pub fn analyze_nested(archive: &Path, relative_path: &str) -> Option<InstallerAnalysis> {
    let wanted = relative_path.trim().replace('\\', "/");
    let mut archive = zip::ZipArchive::new(std::fs::File::open(archive).ok()?).ok()?;
    let index = (0..archive.len()).find(|&index| {
        archive
            .by_index_raw(index)
            .is_ok_and(|entry| entry.name().replace('\\', "/").eq_ignore_ascii_case(&wanted))
    })?;
    let mut entry = archive.by_index(index).ok()?.take(MAX_DOWNLOAD_SIZE);
    let (temp, mut file) = TempFile::create().ok()?;
    std::io::copy(&mut entry, &mut file).ok()?;
    drop(file);
    Some(analyze_file(&temp.0))
}

/// Only public HTTPS addresses are allowed. The second message is for a redirect.
fn check_address(url: &reqwest::Url) -> Result<(), [&'static str; 2]> {
    if url.scheme() != "https" {
        return Err(["Only HTTPS URLs are allowed", "Redirect to non-HTTPS URL is not allowed"]);
    }
    if is_private_host(url.host_str().unwrap_or("")) {
        return Err([
            "Downloads from private/internal networks are not allowed",
            "Redirect to private/internal network is not allowed",
        ]);
    }
    Ok(())
}

const MAX_REDIRECTS: usize = 10;

/// Some sites, such as SourceForge, choose the file by the system named here.
const DOWNLOAD_USER_AGENT: &str = "UniCreate/1.0 (Windows NT 10.0; Win64; x64)";

/// The server has answered, the file itself has not been read yet.
pub struct Download {
    response: reqwest::Response,
    file_name: String,
    arch_in_url: Option<&'static str>,
    /// The URL for the manifest.
    pub url: InstallerUrl,
}

/// Starts the download of `url`.
pub async fn open(url: &str) -> Result<Download, String> {
    open_checked(url, check_address).await
}

async fn open_checked(
    url: &str,
    check: fn(&reqwest::Url) -> Result<(), [&'static str; 2]>,
) -> Result<Download, String> {
    let entered = reqwest::Url::parse(url).map_err(|_| "Invalid URL".to_string())?;
    check(&entered).map_err(|[message, _]| message.to_string())?;

    let redirects = Arc::new(Mutex::new(Vec::new()));
    let seen = redirects.clone();
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        seen.lock().unwrap_or_else(|e| e.into_inner()).push(attempt.url().clone());
        if attempt.previous().len() > MAX_REDIRECTS {
            attempt.error("too many redirects")
        } else if check(attempt.url()).is_err() {
            attempt.stop()
        } else {
            attempt.follow()
        }
    });
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .connect_timeout(std::time::Duration::from_secs(30))
        .redirect(policy)
        .build()
        .map_err(|e| format!("Client error: {}", e))?;

    let response = client
        .get(entered.clone())
        .header("User-Agent", DOWNLOAD_USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("Download failed: {}", e))?;

    let redirects = std::mem::take(&mut *redirects.lock().unwrap_or_else(|e| e.into_inner()));
    for address in &redirects {
        check(address).map_err(|[_, message]| message.to_string())?;
    }
    if !response.status().is_success() {
        return Err(format!("HTTP error: {}", response.status()));
    }

    let url = InstallerUrl::resolve(url, &redirects);
    let of_version = reqwest::Url::parse(&url.url).ok();
    let addresses = || of_version.iter().chain([&entered]);
    let file_name = response
        .headers()
        .get("content-disposition")
        .and_then(|header| header.to_str().ok())
        .and_then(name_in_header)
        .or_else(|| addresses().chain(&redirects).find_map(installer_name))
        .or_else(|| last_segment(&entered))
        .unwrap_or_else(|| "unknown".to_string());
    let arch_in_url = addresses().find_map(latest_url::architecture);
    Ok(Download {
        response,
        file_name: safe_name(&file_name),
        arch_in_url,
        url,
    })
}

/// `attachment; filename="setup.exe"; size=1`
fn name_in_header(value: &str) -> Option<String> {
    let (_, name) = value.split_once("filename=")?;
    let name = match name.trim_start().strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => name.split(';').next()?.trim(),
    };
    Some(name.to_string()).filter(|name| !name.is_empty())
}

fn last_segment(url: &reqwest::Url) -> Option<String> {
    url.path().rsplit('/').next().filter(|name| !name.is_empty()).map(str::to_string)
}

/// The file name of an installer in a URL. Mostly at the end of the path, but there are also
/// addresses such as `/setup.msi/download` and `/get?file=setup.msi`.
fn installer_name(url: &reqwest::Url) -> Option<String> {
    let folders = url.path().rsplit('/').map(str::to_string);
    let query = url.query_pairs().map(|(_, value)| value.rsplit('/').next().unwrap_or_default().to_string());
    folders.chain(query).find(|name| detect_installer_type(name).is_some())
}

/// Strips path components and the characters that file names cannot have.
pub fn safe_name(name: &str) -> String {
    Path::new(name)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string())
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
}

/// A link to a page, such as `github.com/owner/repo/releases/latest`, answers with HTML.
fn is_web_page(path: &Path) -> bool {
    let mut start = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(512).read_to_end(&mut start);
    }
    let text = String::from_utf8_lossy(&start).to_ascii_lowercase();
    let text = text.trim_start_matches(|c: char| c == '\u{feff}' || c.is_whitespace());
    ["<!doctype html", "<html"].iter().any(|tag| text.starts_with(tag))
}

impl Download {
    /// Size of the file, when the server says it.
    pub fn size(&self) -> Option<u64> {
        self.response.content_length()
    }

    /// Hashes the file and reads what it is. With `nested_path`, also reads the installer at
    /// that path when the file is an archive. Nothing is kept on disk.
    pub async fn read(
        self,
        nested_path: Option<String>,
    ) -> Result<(HashResult, Option<InstallerAnalysis>), String> {
        let (temp, mut temp_file) = TempFile::create()?;
        let mut hasher = Sha256::new();
        let mut file_size: u64 = 0;

        let mut stream = self.response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("Stream error: {}", e))?;
            file_size += chunk.len() as u64;
            if file_size > MAX_DOWNLOAD_SIZE {
                return Err("File too large (max 2 GB)".to_string());
            }
            hasher.update(&chunk);
            temp_file.write_all(&chunk).map_err(|e| format!("Write error: {}", e))?;
        }
        drop(temp_file);
        let sha256 = format!("{:X}", hasher.finalize());

        let (file_name, arch_in_url) = (self.file_name, self.arch_in_url);
        tokio::task::spawn_blocking(move || {
            if is_web_page(&temp.0) {
                return Err("The URL leads to a web page, not to an installer".to_string());
            }
            let mut result = describe_file(&temp.0, file_name, sha256, file_size);
            result.detected_arch = result.detected_arch.or(arch_in_url.map(str::to_string));
            let nested = nested_path.and_then(|path| analyze_nested(&temp.0, &path));
            Ok((result, nested))
        })
        .await
        .map_err(|e| format!("Analysis failed: {}", e))?
    }
}

/// The URL for the manifest, when the file behind `url` is already on this computer. The file
/// may not be online yet, so a failed request is not an error.
pub async fn url_for_local_file(url: &str, file_size: u64) -> Result<InstallerUrl, String> {
    url_for_local_file_checked(url, file_size, check_address).await
}

async fn url_for_local_file_checked(
    url: &str,
    file_size: u64,
    check: fn(&reqwest::Url) -> Result<(), [&'static str; 2]>,
) -> Result<InstallerUrl, String> {
    let entered = InstallerUrl::unresolved(url);
    if !entered.may_change {
        return Ok(entered);
    }
    match open_checked(url, check).await {
        Ok(download) if download.size().is_some_and(|size| size != file_size) => {
            Err("The URL now leads to another file than the selected one".to_string())
        }
        Ok(download) => Ok(download.url),
        Err(_) => Ok(entered),
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct OutdatedUrl {
    pub url: String,
    /// Why the file could not be checked. None: it is another file than the one hashed.
    pub error: Option<String>,
}

/// The URLs in the manifest whose file is no longer the one that was hashed.
pub async fn changed_urls(files: &[crate::yaml_generator::YamlFile]) -> Result<Vec<OutdatedUrl>, String> {
    changed_urls_checked(files, check_address).await
}

async fn changed_urls_checked(
    files: &[crate::yaml_generator::YamlFile],
    check: fn(&reqwest::Url) -> Result<(), [&'static str; 2]>,
) -> Result<Vec<OutdatedUrl>, String> {
    let mut changed = Vec::new();
    for hashed in latest_url::urls_to_check(files)? {
        let url = hashed.installer_url;
        let file = match open_checked(&url, check).await {
            Ok(download) => download.read(None).await,
            Err(error) => Err(error),
        };
        match file {
            Ok((file, _)) if file.sha256.eq_ignore_ascii_case(&hashed.installer_sha256) => {}
            Ok(_) => changed.push(OutdatedUrl { url, error: None }),
            Err(error) => changed.push(OutdatedUrl { url, error: Some(error) }),
        }
    }
    Ok(changed)
}

fn describe_file(path: &Path, file_name: String, sha256: String, file_size: u64) -> HashResult {
    let detected_type = detect_installer_type(&file_name);
    let signature_sha256 = match detected_type.as_deref() {
        Some("msix") => extract_msix_signature_hash(path),
        _ => None,
    };
    HashResult {
        sha256,
        file_size,
        detected_arch: detect_architecture(&file_name),
        file_name,
        detected_type,
        signature_sha256,
        analysis: analyze_file(path),
        file_path: None,
    }
}

pub fn hash_local_file(path: &str) -> Result<HashResult, String> {
    let file_path = Path::new(path)
        .canonicalize()
        .map_err(|_| "File not found or inaccessible".to_string())?;

    let file_name = file_path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string());
    if detect_installer_type(&file_name).is_none() {
        return Err("Unsupported file type. Only installer files (.exe, .msi, .msix, .appx, .zip, .ttf, .otf, .ttc) are allowed.".to_string());
    }

    let file = std::fs::File::open(&file_path).map_err(|e| format!("Cannot open: {}", e))?;
    let (hash, file_size) = hash(file).map_err(|e| format!("Read error: {}", e))?;

    let mut result = describe_file(&file_path, file_name, hash, file_size);
    result.file_path = Some(file_path.to_string_lossy().into_owned());
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leftovers() -> usize {
        let prefix = format!("unicreate_{}_", std::process::id());
        std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
            .count()
    }

    /// Only one test at a time, because `leftovers` counts the files of the whole process.
    static DOWNLOADS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    enum Answer {
        File(Vec<u8>),
        Redirect(&'static str),
    }

    /// Answers by path over HTTP and returns the address. A path that is listed more than once
    /// gets its answers one after the other, and then keeps the last one.
    async fn serve(answers: Vec<(&'static str, Answer)>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let mut answers = answers;
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut request = [0u8; 4096];
                let length = socket.read(&mut request).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let path = request.split(' ').nth(1).unwrap_or_default();
                let matching = |(of, _): &(&str, Answer)| *of == path;
                let mut reply = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec();
                if let Some(at) = answers.iter().position(matching) {
                    reply = match &answers[at].1 {
                        Answer::File(body) => {
                            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                            [head.as_bytes(), body].concat()
                        }
                        Answer::Redirect(to) => {
                            format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
                        }
                    };
                    if answers.iter().filter(|answer| matching(answer)).count() > 1 {
                        answers.remove(at);
                    }
                }
                let _ = socket.write_all(&reply).await;
            }
        });
        address
    }

    async fn open_local(url: &str) -> Result<Download, String> {
        open_checked(url, |_| Ok(())).await
    }

    #[tokio::test]
    async fn a_download_is_hashed_analyzed_and_not_kept() {
        let _one_at_a_time = DOWNLOADS.lock().await;
        // Any program will do: this test itself is one.
        let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let expected = format!("{:X}", Sha256::digest(&program));

        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        archive.start_file("Dir/Setup.exe", zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(&program).unwrap();
        let archive = archive.finish().unwrap().into_inner();

        let site = serve(vec![
            ("/1.0/setup.exe", Answer::File(program.clone())),
            ("/1.0/app.zip", Answer::File(archive)),
            ("/latest", Answer::File(b"\n<!DOCTYPE html><title>Releases</title>".to_vec())),
        ])
        .await;

        let (result, nested) =
            open_local(&format!("{site}/1.0/setup.exe")).await.unwrap().read(None).await.unwrap();
        assert_eq!((result.sha256, result.file_size), (expected, program.len() as u64));
        assert_eq!(result.analysis.technology.as_deref(), Some("exe"));
        assert_eq!(nested, None);

        let archive = open_local(&format!("{site}/1.0/app.zip")).await.unwrap();
        let (result, nested) = archive.read(Some(r"dir\setup.exe".into())).await.unwrap();
        assert_eq!(result.analysis, InstallerAnalysis::default());
        assert_eq!(nested.unwrap().technology.as_deref(), Some("exe"));

        let page = open_local(&format!("{site}/latest")).await.unwrap().read(None).await;
        assert_eq!(page.unwrap_err(), "The URL leads to a web page, not to an installer");

        assert_eq!(leftovers(), 0);
    }

    #[tokio::test]
    async fn a_latest_url_gives_the_url_the_name_and_the_hash_of_the_version() {
        let _one_at_a_time = DOWNLOADS.lock().await;
        let site = serve(vec![
            ("/latest?arch=x64", Answer::Redirect("/releases/2.0.1/Setup.exe")),
            ("/latest?arch=x64", Answer::Redirect("/releases/2.1.0/Setup.exe")),
            ("/releases/2.0.1/Setup.exe", Answer::Redirect("/blob?sig=1")),
            ("/blob?sig=1", Answer::File(b"old".to_vec())),
            ("/releases/2.1.0/Setup.exe", Answer::File(b"newer".to_vec())),
        ])
        .await;
        let latest = format!("{site}/latest?arch=x64");

        for (version, content) in [("2.0.1", "old"), ("2.1.0", "newer")] {
            let download = open_local(&latest).await.unwrap();
            assert_eq!(download.url.url, format!("{site}/releases/{version}/Setup.exe"));
            assert_eq!(download.url.original.as_ref(), Some(&latest));
            assert!(!download.url.may_change);
            let (file, _) = download.read(None).await.unwrap();
            assert_eq!(file.sha256, format!("{:X}", Sha256::digest(content)));
            assert_eq!((file.file_name.as_str(), file.detected_arch.as_deref()), ("Setup.exe", Some("x64")));
        }
    }

    #[tokio::test]
    async fn a_replaced_file_is_found_before_the_submission() {
        let _one_at_a_time = DOWNLOADS.lock().await;
        let site = serve(vec![
            ("/latest/setup.exe", Answer::File(b"one".to_vec())),
            ("/latest/setup.exe", Answer::File(b"two".to_vec())),
        ])
        .await;
        let url = format!("{site}/latest/setup.exe");
        let hash = format!("{:x}", Sha256::digest("one"));
        let files = [crate::yaml_generator::YamlFile {
            file_name: "A.B.installer.yaml".into(),
            // The second one is not asked for: its file does not exist.
            content: format!(
                "Installers:\n- InstallerUrl: {url}\n  InstallerSha256: {hash}\n- InstallerUrl: {site}/1.0/a.exe\n  InstallerSha256: 0\n"
            ),
        }];
        assert_eq!(changed_urls_checked(&files, |_| Ok(())).await, Ok(vec![]));
        assert_eq!(changed_urls_checked(&files, |_| Ok(())).await, Ok(vec![OutdatedUrl { url, error: None }]));
        // Plain HTTP is refused outside of tests.
        let refused = changed_urls(&files).await.unwrap();
        assert_eq!(refused[0].error.as_deref(), Some("Only HTTPS URLs are allowed"));
    }

    #[tokio::test]
    async fn a_local_file_gets_the_url_of_its_version() {
        let site = serve(vec![
            ("/latest", Answer::Redirect("/2.0/setup.exe")),
            ("/2.0/setup.exe", Answer::File(b"12345".to_vec())),
        ])
        .await;
        let url = |address: String, size| async move { url_for_local_file_checked(&address, size, |_| Ok(())).await };

        let found = url(format!("{site}/latest"), 5).await.unwrap();
        assert_eq!((found.url, found.original), (format!("{site}/2.0/setup.exe"), Some(format!("{site}/latest"))));
        assert!(url(format!("{site}/latest"), 6).await.is_err());
        // Not online yet.
        assert!(url(format!("{site}/latest/new.exe"), 5).await.unwrap().may_change);
        assert!(!url(format!("{site}/3.0/new.exe"), 5).await.unwrap().may_change);
    }

    #[test]
    fn a_url_says_the_type_and_the_architecture() {
        for (url, kind, architecture) in [
            ("https://example.com/1.0/setup.msi", Some("msi"), None),
            (" https://example.com/1.0/Setup%20x86.MSI?sig=1#top ", Some("msi"), Some("x86")),
            ("https://github.com/o/r/releases/download/v1/app-arm64.msixbundle", Some("msix"), Some("arm64")),
            ("https://example.com/app.appxbundle", Some("msix"), None),
            ("https://example.com/win64/app.exe", Some("exe"), Some("x64")),
            ("https://example.com/app-portable.exe", Some("portable"), None),
            ("https://example.com/app-1.0.zip", Some("zip"), None),
            ("https://example.com/Some.ttf", Some("font"), None),
            ("https://sourceforge.net/projects/a/files/a/1.0/a-1.0-x64.msi/download", Some("msi"), Some("x64")),
            ("https://example.com/get?os=win&file=dir/setup.exe", Some("exe"), None),
            ("https://example.com/tool.exe/app.msi", Some("msi"), None),
            // Nothing to see before the file is downloaded.
            ("https://aka.ms/app", None, None),
            ("https://github.com/o/r/releases/latest", None, None),
            ("https://example.com/setup.ms", None, None),
            ("setup.msi", None, None),
        ] {
            let expected = InstallerKind {
                installer_type: kind.map(str::to_string),
                architecture: architecture.map(str::to_string),
            };
            assert_eq!(kind_in_url(url), expected, "{url}");
        }
    }

    #[test]
    fn architectures_in_names() {
        for (name, architecture) in [
            ("app-x86_64.exe", Some("x64")),
            ("app_aarch64.msi", Some("arm64")),
            ("app-win-arm.exe", Some("arm")),
            ("app-armv7.zip", Some("arm")),
            ("Alarm-setup.exe", None),
            ("Charm_1.0.msi", None),
        ] {
            assert_eq!(detect_architecture(name).as_deref(), architecture, "{name}");
        }
    }

    #[test]
    fn names_in_headers() {
        for (header, name) in [
            ("attachment; filename=VSCodeUserSetup.exe; filename*=UTF-8''VSCodeUserSetup.exe", Some("VSCodeUserSetup.exe")),
            ("attachment; filename=\"a; b.msi\"; size=1", Some("a; b.msi")),
            ("attachment", None),
            ("attachment; filename=\"\"", None),
        ] {
            assert_eq!(name_in_header(header).as_deref(), name, "{header}");
        }
        assert_eq!(safe_name("../a:b.exe"), "a_b.exe");
    }

    #[tokio::test]
    async fn private_and_plain_http_addresses_are_refused() {
        for url in ["http://example.com/a.exe", "https://127.0.0.1/a.exe", "https://localhost/a.exe", "nonsense"] {
            assert!(open(url).await.is_err(), "{url}");
        }
        for host in ["192.168.1.2", "10.0.0.1", "172.31.0.1", "169.254.1.1", "[::1]", "[fe80::1]", "[fd00::1]", "[::ffff:7f00:1]", "nas.local"] {
            assert!(is_private_host(host), "{host}");
        }
        for host in ["172.32.0.1", "8.8.8.8", "[2606:4700::1]", "fdroid.org", "10.example.com"] {
            assert!(!is_private_host(host), "{host}");
        }
        // Also in the middle of the redirects, and without asking that address.
        let site = serve(vec![("/latest", Answer::Redirect("/private")), ("/private", Answer::File(b"x".to_vec()))]).await;
        let latest = format!("{site}/latest");
        let refused = open_checked(&latest, |url| match url.path() {
            "/private" => Err(["entered", "redirected"]),
            _ => Ok(()),
        });
        assert_eq!(refused.await.err().as_deref(), Some("redirected"));
    }

    /// Asks real sites, without downloading the files.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn latest_urls_of_real_sites() {
        for (url, has_version) in [
            ("https://github.com/jqlang/jq/releases/latest/download/jq-windows-amd64.exe", true),
            ("https://github.com/biomejs/biome/releases/latest/download/biome-win32-x64.exe", true),
            ("https://code.visualstudio.com/sha/download?build=stable&os=win32-x64-user", true),
            ("https://download.mozilla.org/?product=firefox-latest-ssl&os=win64&lang=en-US", true),
            ("https://discord.com/api/downloads/distributions/app/installers/latest?channel=stable&platform=win&arch=x64", true),
            ("https://aka.ms/vs/17/release/vc_redist.x64.exe", true),
            ("https://sourceforge.net/projects/sevenzip/files/latest/download", true),
            ("https://dl.google.com/chrome/install/googlechromestandaloneenterprise64.msi", false),
        ] {
            let download = open(url).await.unwrap();
            println!("{url}\n  {}\n  {} {:?}", download.url.url, download.file_name, download.arch_in_url);
            assert_eq!(download.url.original.is_some(), has_version, "{url}");
            assert_eq!(download.url.may_change, !has_version, "{url}");
            assert!(detect_installer_type(&download.file_name).is_some(), "{url}");
            if has_version {
                // The URL of the version gives the same file, also when it is asked on its own.
                let again = open(&download.url.url).await.unwrap();
                assert_eq!((again.size(), again.url.original.is_some()), (download.size(), false), "{url}");
            }
        }
    }
}
