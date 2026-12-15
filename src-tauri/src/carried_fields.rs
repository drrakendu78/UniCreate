//! Manifest fields that the app does not show. An update takes them over from the previous
//! version, so that they are not lost.
//!
//! Values that belong to one version are left out on purpose: ReleaseDate, the hashes of the
//! installer and its files, ProductCode and DisplayVersion. So is Channel, which winget rejects.
//! The names and the order are those of the schema.

use serde::{Deserialize, Serialize};
use serde_yaml::Value;

use crate::winget_version::mentions_version;

/// Fields of an installer, or of the top level of the installer manifest.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct InstallerFields {
    pub platform: Option<Vec<String>>,
    /// Only for an installer: the app has its own field for the one at the top level.
    #[serde(rename = "MinimumOSVersion")]
    pub minimum_os_version: Option<String>,
    pub nested_installer_type: Option<String>,
    pub nested_installer_files: Option<Vec<NestedFile>>,
    pub installer_success_codes: Option<Vec<i64>>,
    pub expected_return_codes: Option<Vec<ExpectedReturnCode>>,
    pub commands: Option<Vec<String>>,
    pub protocols: Option<Vec<String>>,
    pub file_extensions: Option<Vec<String>>,
    pub dependencies: Option<Dependencies>,
    pub package_family_name: Option<String>,
    pub capabilities: Option<Vec<String>>,
    pub restricted_capabilities: Option<Vec<String>>,
    pub markets: Option<Markets>,
    pub installer_aborts_terminal: Option<bool>,
    pub install_location_required: Option<bool>,
    pub require_explicit_upgrade: Option<bool>,
    pub display_install_warnings: Option<bool>,
    #[serde(rename = "UnsupportedOSArchitectures")]
    pub unsupported_os_architectures: Option<Vec<String>>,
    pub unsupported_arguments: Option<Vec<String>>,
    pub apps_and_features_entries: Option<Vec<AppsAndFeaturesEntry>>,
    pub installation_metadata: Option<InstallationMetadata>,
    pub download_command_prohibited: Option<bool>,
    pub repair_behavior: Option<String>,
    pub archive_binaries_depend_on_path: Option<bool>,
    pub authentication: Option<Authentication>,
    pub desired_state_configuration: Option<DesiredStateConfiguration>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct NestedFile {
    pub relative_file_path: String,
    pub portable_command_alias: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ExpectedReturnCode {
    pub installer_return_code: Option<i64>,
    pub return_response: Option<String>,
    pub return_response_url: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Dependencies {
    pub windows_features: Option<Vec<String>>,
    pub windows_libraries: Option<Vec<String>>,
    pub package_dependencies: Option<Vec<PackageDependency>>,
    pub external_dependencies: Option<Vec<String>>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PackageDependency {
    pub package_identifier: Option<String>,
    pub minimum_version: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Markets {
    pub allowed_markets: Option<Vec<String>>,
    pub excluded_markets: Option<Vec<String>>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppsAndFeaturesEntry {
    pub display_name: Option<String>,
    pub publisher: Option<String>,
    pub upgrade_code: Option<String>,
    pub installer_type: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct InstallationMetadata {
    pub default_install_location: Option<String>,
    pub files: Option<Vec<InstalledFile>>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct InstalledFile {
    pub relative_file_path: String,
    pub file_type: Option<String>,
    pub invocation_parameter: Option<String>,
    pub display_name: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Authentication {
    pub authentication_type: Option<String>,
    pub microsoft_entra_id_authentication_info: Option<EntraIdInfo>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct EntraIdInfo {
    pub resource: Option<String>,
    pub scope: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DesiredStateConfiguration {
    pub power_shell: Option<Vec<PowerShellModule>>,
    #[serde(rename = "DSCv3")]
    pub dsc_v3: Option<DscV3>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PowerShellModule {
    pub repository_url: Option<String>,
    pub module_name: Option<String>,
    pub resources: Option<Vec<PowerShellResource>>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PowerShellResource {
    pub name: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DscV3 {
    pub resources: Option<Vec<DscV3Resource>>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct DscV3Resource {
    pub r#type: Option<String>,
}

/// Fields of a locale manifest.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct LocaleFields {
    pub agreements: Option<Vec<Agreement>>,
    pub purchase_url: Option<String>,
    pub installation_notes: Option<String>,
    pub documentations: Option<Vec<Documentation>>,
    pub icons: Option<Vec<Icon>>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Agreement {
    pub agreement_label: Option<String>,
    pub agreement: Option<String>,
    pub agreement_url: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Documentation {
    pub document_label: Option<String>,
    pub document_url: Option<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Icon {
    pub icon_url: Option<String>,
    pub icon_file_type: Option<String>,
    pub icon_resolution: Option<String>,
    pub icon_theme: Option<String>,
    /// Of the file at IconUrl, whatever the version of the package.
    pub icon_sha256: Option<String>,
}

/// Without the empty values, at any depth. `None` when nothing is left.
fn without_empty(value: Value) -> Option<Value> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text).filter(|t| !t.trim().is_empty()).map(Value::String),
        Value::Sequence(items) => {
            let items: Vec<Value> = items.into_iter().filter_map(without_empty).collect();
            Some(items).filter(|i| !i.is_empty()).map(Value::Sequence)
        }
        Value::Mapping(entries) => {
            let entries: serde_yaml::Mapping = entries
                .into_iter()
                .filter_map(|(key, value)| Some((key, without_empty(value)?)))
                .collect();
            Some(entries).filter(|e| !e.is_empty()).map(Value::Mapping)
        }
        other => Some(other),
    }
}

fn to_yaml(fields: &impl Serialize, indent: &str) -> String {
    let value = serde_yaml::to_value(fields).expect("texts, numbers, lists and structs");
    let Some(value) = without_empty(value) else {
        return String::new();
    };
    let yaml = serde_yaml::to_string(&value).expect("texts, numbers, lists and structs");
    yaml.lines()
        .map(|line| if line.is_empty() { "\n".to_string() } else { format!("{indent}{line}\n") })
        .collect()
}

impl LocaleFields {
    pub fn from_yaml(yaml: &str) -> Result<Option<Self>, serde_yaml::Error> {
        let fields: Self = serde_yaml::from_str(yaml)?;
        Ok(Some(fields).filter(|f| !f.to_yaml().is_empty()))
    }

    pub fn to_yaml(&self) -> String {
        to_yaml(self, "")
    }
}

impl InstallerFields {
    /// The fields at the top level of the installer manifest of `version`, then those of each
    /// installer.
    pub fn from_yaml(yaml: &str, version: &str) -> Result<(Option<Self>, Vec<Option<Self>>), serde_yaml::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct InstallerList {
            #[serde(default)]
            installers: Vec<InstallerFields>,
        }

        let shared = Self { minimum_os_version: None, ..serde_yaml::from_str(yaml)? };
        let list: InstallerList = serde_yaml::from_str(yaml)?;
        Ok((
            shared.for_new_version(version),
            list.installers.into_iter().map(|own| own.for_new_version(version)).collect(),
        ))
    }

    /// Each line starts with `indent`.
    pub fn to_yaml(&self, indent: &str) -> String {
        to_yaml(self, indent)
    }

    fn unless_empty(self) -> Option<Self> {
        Some(self).filter(|fields| !fields.to_yaml("").is_empty())
    }

    /// Drops the names and paths that contain the previous version.
    fn for_new_version(mut self, previous: &str) -> Option<Self> {
        let outdated = |text: &String| mentions_version(text, previous);

        // One missing file would make the list wrong: without it, the user has to fill it in.
        self.nested_installer_files =
            self.nested_installer_files.filter(|files| !files.iter().any(|f| outdated(&f.relative_file_path)));

        if let Some(entries) = &mut self.apps_and_features_entries {
            let mut kept: Vec<AppsAndFeaturesEntry> = Vec::new();
            for mut entry in std::mem::take(entries) {
                entry.display_name = entry.display_name.filter(|name| !outdated(name));
                // Entries may only have differed in what is left out, and must be unique.
                if entry != AppsAndFeaturesEntry::default() && !kept.contains(&entry) {
                    kept.push(entry);
                }
            }
            *entries = kept;
        }
        if let Some(metadata) = &mut self.installation_metadata {
            metadata.default_install_location = metadata.default_install_location.take().filter(|path| !outdated(path));
            if let Some(files) = &mut metadata.files {
                files.retain(|file| !outdated(&file.relative_file_path));
                for file in files {
                    file.display_name = file.display_name.take().filter(|name| !outdated(name));
                }
            }
        }
        self.unless_empty()
    }

    /// What still applies to an installer that is for another architecture than the one the
    /// fields come from, or that was built with another tool.
    pub fn for_installer(mut self, same_architecture: bool, same_tool: bool) -> Option<Self> {
        if !same_architecture {
            self.dependencies = None;
            self.unsupported_os_architectures = None;
        }
        if !same_tool {
            self.platform = None;
            self.minimum_os_version = None;
            self.installer_success_codes = None;
            self.expected_return_codes = None;
            self.package_family_name = None;
            self.capabilities = None;
            self.restricted_capabilities = None;
            self.install_location_required = None;
            self.unsupported_arguments = None;
            self.repair_behavior = None;
        }
        if !(same_architecture && same_tool) {
            self.nested_installer_type = None;
            self.nested_installer_files = None;
            self.apps_and_features_entries = None;
            self.installation_metadata = None;
        }
        self.unless_empty()
    }

    /// Without the installer inside the archive, when the user said which one it is.
    pub fn without_nested_installer(mut self) -> Option<Self> {
        self.nested_installer_type = None;
        self.nested_installer_files = None;
        self.unless_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every field of the schema that is taken over, as the app writes it.
    const ALL: &str = r"Platform:
- Windows.Desktop
NestedInstallerType: portable
NestedInstallerFiles:
- RelativeFilePath: bin/app.exe
  PortableCommandAlias: app
InstallerSuccessCodes:
- -5
- 4294967295
ExpectedReturnCodes:
- InstallerReturnCode: 1603
  ReturnResponse: custom
  ReturnResponseUrl: https://e.com/1603
Commands:
- app
Protocols:
- app
FileExtensions:
- '001'
- 7z
- '1.10'
Dependencies:
  WindowsFeatures:
  - NetFx3
  WindowsLibraries:
  - lib
  PackageDependencies:
  - PackageIdentifier: A.Runtime
    MinimumVersion: '1.10'
  ExternalDependencies:
  - other
PackageFamilyName: App_8wekyb3d8bbwe
Capabilities:
- internetClient
RestrictedCapabilities:
- runFullTrust
Markets:
  AllowedMarkets:
  - US
InstallerAbortsTerminal: true
InstallLocationRequired: false
RequireExplicitUpgrade: true
DisplayInstallWarnings: true
UnsupportedOSArchitectures:
- arm
UnsupportedArguments:
- log
AppsAndFeaturesEntries:
- DisplayName: App
  Publisher: E
  UpgradeCode: '{1}'
  InstallerType: msi
InstallationMetadata:
  DefaultInstallLocation: '%ProgramFiles%\App'
  Files:
  - RelativeFilePath: app.exe
    FileType: launch
    InvocationParameter: --x
    DisplayName: App
DownloadCommandProhibited: true
RepairBehavior: modify
ArchiveBinariesDependOnPath: true
Authentication:
  AuthenticationType: microsoftEntraId
  MicrosoftEntraIdAuthenticationInfo:
    Resource: r
    Scope: s
DesiredStateConfiguration:
  PowerShell:
  - RepositoryUrl: https://e.com
    ModuleName: M
    Resources:
    - Name: R
  DSCv3:
    Resources:
    - Type: E.App/R
";

    fn shared(yaml: &str, version: &str) -> Option<InstallerFields> {
        InstallerFields::from_yaml(yaml, version).unwrap().0
    }

    #[test]
    fn every_field_is_read_and_written_again() {
        assert_eq!(shared(ALL, "5.0").unwrap().to_yaml(""), ALL);

        let indented: String = ALL.lines().map(|line| format!("  {line}\n")).collect();
        let yaml = format!("MinimumOSVersion: 10.0.0.0\nInstallers:\n- MinimumOSVersion: 10.0.1.0\n{indented}- Architecture: x64\n");
        let (shared, own) = InstallerFields::from_yaml(&yaml, "5.0").unwrap();
        // The app has a field of its own for the one at the top level.
        assert_eq!(shared, None);
        assert_eq!(own.len(), 2);
        assert_eq!(own[1], None);
        assert_eq!(
            own[0].as_ref().unwrap().to_yaml("  "),
            indented.replacen("  - Windows.Desktop\n", "  - Windows.Desktop\n  MinimumOSVersion: 10.0.1.0\n", 1)
        );
    }

    #[test]
    fn the_app_passes_the_fields_on_unchanged() {
        let fields = shared(ALL, "5.0").unwrap();
        let json = serde_json::to_string(&fields).unwrap();
        assert_eq!(serde_json::from_str::<InstallerFields>(&json).unwrap(), fields);
    }

    #[test]
    fn values_of_the_previous_version_are_left_out() {
        let yaml = r"PackageVersion: 1.2.3
ReleaseDate: 2026-01-02
ProductCode: '{old}'
NestedInstallerFiles:
- RelativeFilePath: readme.exe
- RelativeFilePath: app-1.2.3/app.exe
AppsAndFeaturesEntries:
- DisplayName: App 1.2.3
  DisplayVersion: 1.2.3.4
  ProductCode: '{old}'
- DisplayName: App
  DisplayVersion: 1.2.3.4
  ProductCode: '{old-x86}'
- DisplayName: App
  ProductCode: '{old-x64}'
InstallationMetadata:
  DefaultInstallLocation: '%ProgramFiles%\App\1.2'
  Files:
  - RelativeFilePath: app.exe
    FileSha256: 00
    DisplayName: App 1.2.3
  - RelativeFilePath: 1.2.3/app.exe
Installers:
- InstallerSha256: 00
  SignatureSha256: 00
  ProductCode: '{old}'
  ReleaseDate: 2026-01-02
  AppsAndFeaturesEntries:
  - ProductCode: '{old}'
";
        let (shared, own) = InstallerFields::from_yaml(yaml, "1.2.3").unwrap();
        assert_eq!(
            shared.unwrap().to_yaml(""),
            "AppsAndFeaturesEntries:\n- DisplayName: App\nInstallationMetadata:\n  Files:\n  - RelativeFilePath: app.exe\n"
        );
        assert_eq!(own, [None]);
    }

    #[test]
    fn empty_values_are_not_written() {
        let yaml = "Commands:\nProtocols: []\nPackageFamilyName: ''\nDependencies:\n  WindowsFeatures: []\n";
        assert_eq!(shared(yaml, "1"), None);
        assert_eq!(LocaleFields::from_yaml("InstallationNotes: ' '\nIcons: []\nDocumentations:\n- DocumentLabel: ''\n").unwrap(), None);

        let yaml = "Documentations:\n- DocumentLabel: ''\n  DocumentUrl: https://e.com\n";
        let fields = LocaleFields::from_yaml(yaml).unwrap().unwrap();
        assert_eq!(fields.to_yaml(), "Documentations:\n- DocumentUrl: https://e.com\n");
    }

    #[test]
    fn locale_fields_are_read_and_written_again() {
        let yaml = "Agreements:
- AgreementLabel: EULA
  Agreement: |-
    First line

    Last: line
  AgreementUrl: https://e.com/eula
PurchaseUrl: https://e.com/buy
InstallationNotes: |-
  Note
  another
Documentations:
- DocumentLabel: 常见问题
  DocumentUrl: https://e.com/faq
Icons:
- IconUrl: https://e.com/a.png
  IconFileType: png
  IconResolution: 32x32
  IconTheme: dark
  IconSha256: AB
";
        assert_eq!(LocaleFields::from_yaml(yaml).unwrap().unwrap().to_yaml(), yaml);
    }

    #[test]
    fn another_architecture_or_tool_keeps_what_still_applies() {
        let fields = shared(ALL, "5.0").unwrap();
        assert_eq!(fields.clone().for_installer(true, true), Some(fields.clone()));

        let other_arch = fields.clone().for_installer(false, true).unwrap();
        assert!(other_arch.commands.is_some() && other_arch.expected_return_codes.is_some());
        assert!(other_arch.dependencies.is_none() && other_arch.apps_and_features_entries.is_none());

        let other_tool = fields.for_installer(true, false).unwrap();
        assert!(other_tool.commands.is_some() && other_tool.dependencies.is_some());
        assert!(other_tool.package_family_name.is_none() && other_tool.installation_metadata.is_none());

        let only_tool = InstallerFields { repair_behavior: Some("modify".into()), ..Default::default() };
        assert_eq!(only_tool.for_installer(true, false), None);
    }
}
