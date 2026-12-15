//! What has to be done before a pull request is sent to winget-pkgs, and its text. Both follow
//! the template of the repository (`.github/PULL_REQUEST_TEMPLATE.md`).

use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::yaml_generator::{YamlFile, MANIFEST_SCHEMA_VERSION};

/// The points of the checklist that only the user can know.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Confirmations {
    pub cla_signed: bool,
    pub install_tested: bool,
    /// Number of the issue in winget-pkgs. None: there is none.
    pub issue: Option<u64>,
}

impl Confirmations {
    pub fn check(&self) -> Result<(), String> {
        if self.cla_signed && self.install_tested {
            Ok(())
        } else {
            Err("The checklist is not complete".to_string())
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Validation {
    pub passed: bool,
    /// All files use the schema that the pull request template asks for.
    pub current_schema: bool,
    /// What winget reports: errors, or warnings when it passed. Empty without any.
    pub output: String,
}

/// The manifest in a folder of its own, deleted when it goes out of scope.
struct ManifestFolder(PathBuf);

impl ManifestFolder {
    fn create(files: &[YamlFile]) -> Result<Self, String> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static COUNTER: AtomicU32 = AtomicU32::new(0);

        if files.is_empty() {
            return Err("There is no manifest to check".to_string());
        }
        for file in files {
            let name = &file.file_name;
            if !name.ends_with(".yaml") || name.contains(['/', '\\', ':']) || name.contains("..") {
                return Err(format!("Invalid file name: {}", name));
            }
        }
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let folder = Self(std::env::temp_dir().join(format!(
            "unicreate-manifest-{}-{}-{}",
            std::process::id(),
            unique,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )));
        std::fs::create_dir(&folder.0).map_err(|e| format!("Cannot create directory: {}", e))?;
        for file in files {
            std::fs::write(folder.0.join(&file.file_name), &file.content)
                .map_err(|e| format!("Cannot write file: {}", e))?;
        }
        Ok(folder)
    }
}

impl Drop for ManifestFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// APPINSTALLER_CLI_ERROR_MANIFEST_VALIDATION_WARNING: valid, with warnings.
const VALID_WITH_WARNINGS: i32 = 0x8A15_0028_u32 as i32;

fn start_error(error: std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => {
            "winget was not found. Install \"App Installer\" from the Microsoft Store.".to_string()
        }
        _ => format!("Cannot start winget: {}", error),
    }
}

/// Runs winget in the background.
async fn winget(arguments: &[&str], path: Option<&Path>) -> Result<Output, String> {
    let mut command = tokio::process::Command::new("winget");
    command.args(arguments).args(path).arg("--disable-interactivity").kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    tokio::time::timeout(Duration::from_secs(120), command.output())
        .await
        .map_err(|_| "winget did not answer".to_string())?
        .map_err(start_error)
}

/// `1.28` for `1.28.0`, as in the pull request template.
fn short_schema_version() -> &'static str {
    MANIFEST_SCHEMA_VERSION.rsplit_once('.').map_or(MANIFEST_SCHEMA_VERSION, |(short, _)| short)
}

fn uses_current_schema(file: &YamlFile) -> bool {
    #[derive(Deserialize)]
    struct Manifest {
        #[serde(rename = "ManifestVersion")]
        manifest_version: String,
    }
    serde_yaml::from_str::<Manifest>(&file.content)
        .is_ok_and(|manifest| manifest.manifest_version == MANIFEST_SCHEMA_VERSION)
}

/// `winget validate --manifest <path>`
pub async fn validate(files: &[YamlFile]) -> Result<Validation, String> {
    let folder = ManifestFolder::create(files)?;
    let output = winget(&["validate", "--manifest"], Some(&folder.0)).await?;
    let code = output.status.code();
    let text = [output.stdout, output.stderr].concat();
    Ok(Validation {
        passed: matches!(code, Some(0 | VALID_WITH_WARNINGS)),
        current_schema: files.iter().all(uses_current_schema),
        output: match code {
            Some(0) => String::new(),
            _ => String::from_utf8_lossy(&text).trim().to_string(),
        },
    })
}

/// Whether winget may install from a manifest on this computer. An administrator has to allow it.
async fn allows_local_manifests() -> bool {
    // When the settings cannot be read, winget tells the user itself.
    let Ok(output) = winget(&["settings", "export"], None).await else {
        return true;
    };
    serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .ok()
        .and_then(|settings| settings["adminSettings"]["LocalManifestFiles"].as_bool())
        .unwrap_or(true)
}

/// `winget install --manifest <path>`, in a window of its own: it shows the progress and may ask
/// the user to accept an agreement.
pub async fn test_install(files: &[YamlFile]) -> Result<(), String> {
    let folder = ManifestFolder::create(files)?;
    if !allows_local_manifests().await {
        return Err("winget may not install local manifests on this computer. Run this command once as administrator: winget settings --enable LocalManifestFiles".to_string());
    }
    let mut command = tokio::process::Command::new("winget");
    command.args(["install", "--manifest"]).arg(&folder.0).arg("--wait");
    #[cfg(windows)]
    command.creation_flags(CREATE_NEW_CONSOLE);
    let status = command.status().await.map_err(start_error)?;
    match status.code() {
        Some(0) => Ok(()),
        Some(code) => Err(format!("The installation did not succeed (winget error 0x{:08X})", code)),
        None => Err("The installation was interrupted".to_string()),
    }
}

/// Whether the title of a pull request names this version of the package.
pub fn is_same_change(title: &str, package_id: &str, version: &str) -> bool {
    let mut words = title.split(|c: char| c.is_whitespace() || ",:;()[]".contains(c)).filter(|w| !w.is_empty());
    let names = |word: &str| word.eq_ignore_ascii_case(package_id);
    words.clone().any(names)
        && words.any(|word| !names(word) && crate::winget_version::compare(word, version).is_eq())
}

/// The text of the pull request. Everything in it is ticked, so it must only be used after
/// `Confirmations::check`, `validate` and the search for other pull requests.
pub fn pull_request_body(package_id: &str, version: &str, is_update: bool, issue: Option<u64>) -> String {
    let kind = if is_update { "New version" } else { "New package" };
    let issue = match issue {
        Some(number) => format!("Resolves #{number}"),
        None => "Not applicable".to_string(),
    };
    let (schema, short_schema) = (MANIFEST_SCHEMA_VERSION, short_schema_version());
    // The history is found again by "Created with [UniCreate]".
    format!(
        "## 📖 Description

{kind}: {package_id} version {version}

Created with [UniCreate](https://github.com/drrakendu78/UniCreate)

## ✅ Checklist

- [x] Signed the [Contributor License Agreement](https://cla.opensource.microsoft.com)
- [x] Linked to an issue (if applicable)
  - {issue}

## 📦 Manifest Checklist

- [x] Checked that there aren't other open [pull requests](https://github.com/microsoft/winget-pkgs/pulls) for the same manifest update/change
- [x] This PR only modifies one (1) manifest
- [x] Validated manifest locally with `winget validate --manifest <path>` ([validation guide](https://github.com/microsoft/winget-pkgs/blob/master/doc/ValidationFailureGuide.md))
- [x] Tested manifest locally with `winget install --manifest <path>`
- [x] Manifest conforms to the [{short_schema} schema](https://github.com/microsoft/winget-pkgs/tree/master/doc/manifest/schema/{schema})
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, content: &str) -> YamlFile {
        YamlFile { file_name: name.into(), content: content.into() }
    }

    fn manifest(hash: &str) -> Vec<YamlFile> {
        let start = |kind: &str| format!("# yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.1.28.0.schema.json\n\nPackageIdentifier: UniCreateTest.Check\nPackageVersion: 1.0.0\n");
        vec![
            file(
                "UniCreateTest.Check.installer.yaml",
                &format!("{}Installers:\n- Architecture: x64\n  InstallerType: wix\n  InstallerUrl: https://example.com/1.0/a.msi\n  InstallerSha256: {hash}\nManifestType: installer\nManifestVersion: 1.28.0\n", start("installer")),
            ),
            file(
                "UniCreateTest.Check.locale.en-US.yaml",
                &format!("{}PackageLocale: en-US\nPublisher: Test\nPackageName: Check\nLicense: MIT\nShortDescription: Test\nManifestType: defaultLocale\nManifestVersion: 1.28.0\n", start("defaultLocale")),
            ),
            file(
                "UniCreateTest.Check.yaml",
                &format!("{}DefaultLocale: en-US\nManifestType: version\nManifestVersion: 1.28.0\n", start("version")),
            ),
        ]
    }

    #[test]
    fn the_folder_is_deleted_and_names_are_checked() {
        let folder = ManifestFolder::create(&manifest("0")).unwrap();
        let path = folder.0.clone();
        assert_eq!(std::fs::read_dir(&path).unwrap().count(), 3);
        drop(folder);
        assert!(!path.exists());

        assert!(ManifestFolder::create(&[]).is_err());
        for name in ["../a.yaml", r"a\b.yaml", "a.exe", "a:b.yaml"] {
            assert!(ManifestFolder::create(&[file(name, "")]).is_err(), "{name}");
        }
    }

    #[test]
    fn every_point_is_ticked_and_the_history_finds_the_text() {
        let body = pull_request_body("A.B", "1.2", false, None);
        assert_eq!(body.matches("- [x] ").count(), 7);
        assert!(!body.contains("[ ]"));
        assert!(body.contains("New package: A.B version 1.2\n"));
        assert!(body.contains("\n  - Not applicable\n"));
        assert!(body.contains("[1.28 schema](https://github.com/microsoft/winget-pkgs/tree/master/doc/manifest/schema/1.28.0)"));
        assert!(body.contains("Created with [UniCreate]"));

        let body = pull_request_body("A.B", "1.2", true, Some(328283));
        assert!(body.contains("New version: A.B version 1.2\n") && body.contains("\n  - Resolves #328283\n"));
    }

    #[test]
    fn nothing_is_sent_without_the_confirmations_of_the_user() {
        let confirmed = |cla_signed, install_tested| Confirmations { cla_signed, install_tested, issue: None };
        assert!(confirmed(true, true).check().is_ok());
        assert!(confirmed(true, false).check().is_err());
        assert!(confirmed(false, true).check().is_err());
        assert!(Confirmations::default().check().is_err());
    }

    #[test]
    fn pull_requests_for_the_same_version() {
        for title in [
            "New package: LwkMoon.LwkNotch version 0.2.1",
            "Update: lwkmoon.lwknotch to v0.2.1",
            "New version: LwkMoon.LwkNotch version 0.2.1.0 (x64)",
        ] {
            assert!(is_same_change(title, "LwkMoon.LwkNotch", "0.2.1"), "{title}");
        }
        for title in [
            "New version: LwkMoon.LwkNotch version 0.2.10",
            "New version: LwkMoon.LwkNotch.Beta version 0.2.1",
            "New version: Other.App version 0.2.1",
            "LwkMoon.LwkNotch",
        ] {
            assert!(!is_same_change(title, "LwkMoon.LwkNotch", "0.2.1"), "{title}");
        }
    }

    #[test]
    fn another_schema_is_noticed() {
        assert_eq!(short_schema_version(), "1.28");
        assert!(manifest("0").iter().all(uses_current_schema));
        for version in ["ManifestVersion: 1.12.0", "", "ManifestVersion: ["] {
            assert!(!uses_current_schema(&file("a.yaml", version)), "{version}");
        }
    }

    #[tokio::test]
    #[ignore = "needs winget"]
    async fn winget_validates_the_manifest() {
        let good = validate(&manifest(&"A".repeat(64))).await.unwrap();
        assert_eq!(good, Validation { passed: true, current_schema: true, output: String::new() });

        let bad = validate(&manifest("123")).await.unwrap();
        println!("{}", bad.output);
        assert!(!bad.passed && bad.output.contains("InstallerSha256"));

        let mut files = manifest(&"A".repeat(64));
        files[0].content.push_str("NotAField: 1\n");
        let warning = validate(&files).await.unwrap();
        println!("{}", warning.output);
        assert!(warning.passed && warning.output.contains("NotAField"));
    }
}
