use reqwest;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use futures_util::StreamExt;

use crate::installer_analysis::{analyze_file, InstallerAnalysis};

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

/// A file in the temp folder, deleted when it goes out of scope.
struct TempFile(PathBuf);

impl TempFile {
    fn create() -> Result<(Self, std::fs::File), String> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique_id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "unicreate_{}_{}_{}.tmp",
            std::process::id(),
            unique_id,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("Temp file error: {}", e))?;
        Ok((Self(path), file))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn detect_installer_type(filename: &str) -> Option<String> {
    let lower = filename.to_lowercase();
    if lower.ends_with(".msi") {
        Some("msi".to_string())
    } else if lower.ends_with(".msix") || lower.ends_with(".msixbundle") || lower.ends_with(".appx") {
        Some("msix".to_string())
    } else if lower.contains("portable") && lower.ends_with(".exe") {
        Some("portable".to_string())
    } else if lower.ends_with(".exe") {
        Some("exe".to_string())
    } else if lower.ends_with(".zip") {
        Some("zip".to_string())
    } else if lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc") {
        Some("font".to_string())
    } else {
        None
    }
}

pub fn detect_architecture(filename: &str) -> Option<String> {
    let lower = filename.to_lowercase();
    if lower.contains("arm64") || lower.contains("aarch64") {
        Some("arm64".to_string())
    } else if lower.contains("x64") || lower.contains("amd64") || lower.contains("win64") || lower.contains("x86_64") {
        Some("x64".to_string())
    } else if lower.contains("x86") || lower.contains("win32") || lower.contains("ia32") || lower.contains("i686") || lower.contains("i386") {
        Some("x86".to_string())
    } else if lower.contains("arm") {
        Some("arm".to_string())
    } else {
        None
    }
}

fn extract_msix_signature_hash(file_path: &Path) -> Option<String> {
    let file = std::fs::File::open(file_path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let mut signature = archive.by_name("AppxSignature.p7x").ok()?;

    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = signature.read(&mut buf).ok()?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
    }
    Some(format!("{:X}", hasher.finalize()))
}

/// Max download size: 2 GB
const MAX_DOWNLOAD_SIZE: u64 = 2 * 1024 * 1024 * 1024;

fn is_private_host(host: &str) -> bool {
    // IPv4 private ranges
    if host == "localhost" || host == "127.0.0.1" || host == "0.0.0.0"
        || host.ends_with(".local") || host.ends_with(".internal")
        || host.starts_with("10.") || host.starts_with("192.168.")
        || host.starts_with("169.254.")
        || (host.starts_with("172.") && {
            let second: u8 = host.split('.').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            (16..=31).contains(&second)
        })
    {
        return true;
    }
    // IPv6 private ranges
    let lower = host.trim_matches(|c| c == '[' || c == ']').to_lowercase();
    if lower == "::1" || lower == "::0" || lower.starts_with("fe80")
        || lower.starts_with("fc") || lower.starts_with("fd")
        || lower.starts_with("::ffff:127.") || lower.starts_with("::ffff:10.")
        || lower.starts_with("::ffff:192.168.")
        || lower.starts_with("::ffff:169.254.")
    {
        return true;
    }
    false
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

/// Downloads and hashes the file at `url` and reads what it is. With `nested_path`, also reads
/// the installer at that path when the file is an archive. Nothing is kept on disk.
pub async fn download_and_analyze(
    url: &str,
    nested_path: Option<String>,
) -> Result<(HashResult, Option<InstallerAnalysis>), String> {
    // Validate URL: only allow HTTPS from public hosts
    let parsed = reqwest::Url::parse(url).map_err(|_| "Invalid URL".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Only HTTPS URLs are allowed".to_string());
    }
    if is_private_host(parsed.host_str().unwrap_or("")) {
        return Err("Downloads from private/internal networks are not allowed".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .connect_timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|e| format!("Client error: {}", e))?;

    let response = client
        .get(url)
        .header("User-Agent", "UniCreate/1.0")
        .send()
        .await
        .map_err(|e| format!("Download failed: {}", e))?;

    // Verify final URL after redirects is also HTTPS and not private
    let final_url = response.url();
    if final_url.scheme() != "https" {
        return Err("Redirect to non-HTTPS URL is not allowed".to_string());
    }
    if is_private_host(final_url.host_str().unwrap_or("")) {
        return Err("Redirect to private/internal network is not allowed".to_string());
    }

    if !response.status().is_success() {
        return Err(format!("HTTP error: {}", response.status()));
    }

    let raw_name = response
        .headers()
        .get("content-disposition")
        .and_then(|h| h.to_str().ok())
        .and_then(|s| {
            s.split("filename=")
                .nth(1)
                .map(|f| f.trim_matches('"').to_string())
        })
        .unwrap_or_else(|| {
            Path::new(url.split('?').next().unwrap_or(url))
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| "unknown".to_string())
        });
    // Sanitize file_name: strip path components, keep only the basename
    let file_name = Path::new(&raw_name)
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string())
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");

    save_and_analyze(response, file_name, nested_path).await
}

async fn save_and_analyze(
    response: reqwest::Response,
    file_name: String,
    nested_path: Option<String>,
) -> Result<(HashResult, Option<InstallerAnalysis>), String> {
    let (temp, mut temp_file) = TempFile::create()?;
    let mut hasher = Sha256::new();
    let mut file_size: u64 = 0;

    let mut stream = response.bytes_stream();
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

    tokio::task::spawn_blocking(move || {
        let result = describe_file(&temp.0, file_name, sha256, file_size);
        let nested = nested_path.and_then(|path| analyze_nested(&temp.0, &path));
        (result, nested)
    })
    .await
    .map_err(|e| format!("Analysis failed: {}", e))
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

    // Only allow installer file extensions
    let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if !matches!(
        ext.as_str(),
        "exe" | "msi" | "msix" | "msixbundle" | "appx" | "zip" | "ttf" | "otf" | "ttc"
    ) {
        return Err("Unsupported file type. Only installer files (.exe, .msi, .msix, .appx, .zip, .ttf, .otf, .ttc) are allowed.".to_string());
    }

    let file_name = file_path
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let mut file = std::fs::File::open(&file_path).map_err(|e| format!("Cannot open: {}", e))?;
    let mut hasher = Sha256::new();
    let mut file_size: u64 = 0;
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("Read error: {}", e))?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
        file_size += n as u64;
    }
    let hash = format!("{:X}", hasher.finalize());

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

    /// Serves `body` once over HTTP and returns the address.
    async fn serve(body: Vec<u8>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}/setup.exe", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0u8; 4096]).await;
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(&body).await.unwrap();
        });
        address
    }

    #[tokio::test]
    async fn a_download_is_hashed_analyzed_and_not_kept() {
        // Any program will do: this test itself is one.
        let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let expected = format!("{:X}", Sha256::digest(&program));

        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        archive.start_file("Dir/Setup.exe", zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(&program).unwrap();
        let archive = archive.finish().unwrap().into_inner();

        let response = reqwest::get(serve(program.clone()).await).await.unwrap();
        let (result, nested) = save_and_analyze(response, "setup.exe".into(), None).await.unwrap();
        assert_eq!((result.sha256, result.file_size), (expected, program.len() as u64));
        assert_eq!(result.analysis.technology.as_deref(), Some("exe"));
        assert_eq!(nested, None);

        let response = reqwest::get(serve(archive).await).await.unwrap();
        let (result, nested) =
            save_and_analyze(response, "app.zip".into(), Some(r"dir\setup.exe".into())).await.unwrap();
        assert_eq!(result.analysis, InstallerAnalysis::default());
        assert_eq!(nested.unwrap().technology.as_deref(), Some("exe"));

        assert_eq!(leftovers(), 0);
    }

    #[tokio::test]
    async fn private_and_plain_http_addresses_are_refused() {
        for url in ["http://example.com/a.exe", "https://127.0.0.1/a.exe", "https://localhost/a.exe", "nonsense"] {
            assert!(download_and_analyze(url, None).await.is_err(), "{url}");
        }
    }
}