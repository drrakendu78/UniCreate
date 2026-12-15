use serde::{Deserialize, Serialize};

use crate::carried_fields::{InstallerFields, LocaleFields};

pub const MANIFEST_SCHEMA_VERSION: &str = "1.28.0";

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ManifestData {
    pub package_identifier: String,
    pub package_version: String,
    pub default_locale: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "minimumOSVersion")]
    pub minimum_os_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer_defaults: Option<InstallerDefaults>,
    pub installers: Vec<InstallerEntry>,
    pub locale: LocaleData,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub additional_locales: Option<Vec<LocaleData>>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct InstallerDefaults {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer_locale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer_switches: Option<InstallerSwitches>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_modes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade_behavior: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elevation_requirement: Option<String>,
    /// From the previous version, not shown in the app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carried_fields: Option<InstallerFields>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct NestedInstallerFile {
    pub relative_file_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub portable_command_alias: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct InstallerEntry {
    pub architecture: String,
    pub installer_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer_locale: Option<String>,
    pub installer_url: String,
    pub installer_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installer_switches: Option<InstallerSwitches>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_modes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade_behavior: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elevation_requirement: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nested_installer_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nested_installer_files: Option<Vec<NestedInstallerFile>>,
    /// From the previous version, not shown in the app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carried_fields: Option<InstallerFields>,
    /// Shown in the app, not part of the manifest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_switches: Option<ScopeSwitches>,
    /// Shown in the app, not part of the manifest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub switch_note: Option<SwitchNote>,
    /// The "latest version" URL that `installer_url` was found with (see `latest_url.rs`).
    /// Shown in the app, not part of the manifest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_url: Option<String>,
    /// Another file may be behind `installer_url` later on. Not part of the manifest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub url_may_change: bool,
}

/// Arguments that choose the scope, for an installer that supports both.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScopeSwitches {
    pub user: String,
    pub machine: String,
}

/// What the user should know about the arguments that were filled in.
#[derive(Debug, Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SwitchNote {
    /// The tool that built the installer is unknown: the arguments have to be checked.
    Guessed,
    /// NSIS has no standard "do not restart" argument.
    NoRestartArgument,
}

#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstallerSwitches {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silent_with_progress: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interactive: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgrade: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repair: Option<String>,
}

impl InstallerSwitches {
    /// Manifest name and value of every switch that is set, in the order of the schema.
    fn entries(&self) -> impl Iterator<Item = (&'static str, &str)> {
        [
            ("Silent", &self.silent),
            ("SilentWithProgress", &self.silent_with_progress),
            ("Interactive", &self.interactive),
            ("InstallLocation", &self.install_location),
            ("Log", &self.log),
            ("Upgrade", &self.upgrade),
            ("Custom", &self.custom),
            ("Repair", &self.repair),
        ]
        .into_iter()
        .filter_map(|(key, value)| Some((key, value.as_deref().filter(|v| !v.is_empty())?)))
    }

    pub fn is_empty(&self) -> bool {
        self.entries().next().is_none()
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct LocaleData {
    pub package_locale: String,
    pub publisher: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publisher_support_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privacy_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub package_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package_url: Option<String>,
    pub license: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copyright_url: Option<String>,
    pub short_description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moniker: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_notes_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_date: Option<String>,
    /// From the previous version, not shown in the app.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carried_fields: Option<LocaleFields>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct YamlFile {
    pub file_name: String,
    pub content: String,
}

fn opt_field(key: &str, value: &Option<String>) -> String {
    match value {
        Some(v) if !v.is_empty() => format_yaml_field(key, v),
        _ => String::new(),
    }
}

/// For a text that only the default locale requires: the others inherit it from there.
fn inherited_field(key: &str, value: &str) -> String {
    if value.trim().is_empty() {
        String::new()
    } else {
        format_yaml_field(key, value)
    }
}

fn needs_yaml_quotes(value: &str) -> bool {
    if value.is_empty() || value.trim() != value {
        return true;
    }

    let lower = value.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "null" | "~" | "true" | "false" | "yes" | "no" | "on" | "off"
    ) {
        return true;
    }

    let starts_with_special = matches!(
        value.chars().next(),
        Some('-'
            | '?'
            | ':'
            | ','
            | '['
            | ']'
            | '{'
            | '}'
            | '#'
            | '&'
            | '*'
            | '!'
            | '|'
            | '>'
            | '@'
            | '`'
            | '"'
            | '\'')
    );
    if starts_with_special {
        return true;
    }

    value.contains(": ")
        || value.contains(" #")
        || value.ends_with(':')
        || value.contains('\t')
        || value.chars().any(|c| c.is_control())
}

fn format_yaml_scalar(value: &str) -> String {
    if needs_yaml_quotes(value) {
        format!("'{}'", value.replace('\'', "''"))
    } else {
        value.to_string()
    }
}

fn format_yaml_field(key: &str, value: &str) -> String {
    if value.contains('\n') {
        let mut out = format!("{}: |-\n", key);
        for line in value.lines() {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
        out
    } else {
        format!("{}: {}\n", key, format_yaml_scalar(value))
    }
}

fn schema_header(manifest_kind: &str) -> String {
    format!(
        "# yaml-language-server: $schema=https://aka.ms/winget-manifest.{}.{}.schema.json\n\n",
        manifest_kind, MANIFEST_SCHEMA_VERSION
    )
}

fn generate_version_yaml(m: &ManifestData) -> YamlFile {
    let mut content = schema_header("version");
    content.push_str(&format_yaml_field("PackageIdentifier", &m.package_identifier));
    content.push_str(&format_yaml_field("PackageVersion", &m.package_version));
    content.push_str(&format_yaml_field("DefaultLocale", &m.default_locale));
    content.push_str(&format_yaml_field("ManifestType", "version"));
    content.push_str(&format_yaml_field("ManifestVersion", MANIFEST_SCHEMA_VERSION));
    YamlFile {
        file_name: format!("{}.yaml", m.package_identifier),
        content,
    }
}

fn format_switches(indent: &str, switches: &InstallerSwitches) -> String {
    if switches.is_empty() {
        return String::new();
    }
    let mut out = format!("{indent}InstallerSwitches:\n");
    for (key, value) in switches.entries() {
        out.push_str(&format!("{indent}  {key}: {}\n", format_yaml_scalar(value)));
    }
    out
}

/// winget gives an installer every top-level value it does not set itself. A top-level value
/// is only kept when all installers have one of their own: what the app shows for an installer
/// is then what winget uses, also after a value was cleared.
fn shared_scope(m: &ManifestData) -> Option<&String> {
    let scope = m.installer_defaults.as_ref()?.scope.as_ref().filter(|s| !s.is_empty())?;
    m.installers
        .iter()
        .all(|i| i.scope.as_ref().is_some_and(|s| !s.is_empty()))
        .then_some(scope)
}

/// Like [`shared_scope`]. winget inherits switches one by one.
fn shared_switches(m: &ManifestData) -> Option<&InstallerSwitches> {
    let shared = m.installer_defaults.as_ref()?.installer_switches.as_ref()?;
    m.installers
        .iter()
        .all(|installer| {
            installer.installer_switches.as_ref().is_some_and(|own| {
                shared.entries().all(|(key, _)| own.entries().any(|(own_key, _)| own_key == key))
            })
        })
        .then_some(shared)
}

fn generate_installer_yaml(m: &ManifestData) -> YamlFile {
    let mut content = schema_header("installer");
    content.push_str(&format_yaml_field("PackageIdentifier", &m.package_identifier));
    content.push_str(&format_yaml_field("PackageVersion", &m.package_version));

    if let Some(ref os) = m.minimum_os_version {
        if !os.is_empty() {
            content.push_str(&format_yaml_field("MinimumOSVersion", os));
        }
    }

    if let Some(ref defaults) = m.installer_defaults {
        if let Some(ref locale) = defaults.installer_locale {
            if !locale.is_empty() {
                content.push_str(&format_yaml_field("InstallerLocale", locale));
            }
        }
        if let Some(ref installer_type) = defaults.installer_type {
            if !installer_type.is_empty() {
                content.push_str(&format_yaml_field("InstallerType", installer_type));
            }
        }
        if let Some(scope) = shared_scope(m) {
            content.push_str(&format_yaml_field("Scope", scope));
        }
        if let Some(ref ub) = defaults.upgrade_behavior {
            if !ub.is_empty() {
                content.push_str(&format_yaml_field("UpgradeBehavior", ub));
            }
        }
        if let Some(ref er) = defaults.elevation_requirement {
            if !er.is_empty() {
                content.push_str(&format_yaml_field("ElevationRequirement", er));
            }
        }
        if let Some(ref modes) = defaults.install_modes {
            if !modes.is_empty() {
                content.push_str("InstallModes:\n");
                for mode in modes {
                    content.push_str(&format!("- {}\n", format_yaml_scalar(mode)));
                }
            }
        }
        if let Some(switches) = shared_switches(m) {
            content.push_str(&format_switches("", switches));
        }
        if let Some(ref carried) = defaults.carried_fields {
            content.push_str(&carried.to_yaml(""));
        }
    }

    // Helper closures to check if a per-installer value differs from the defaults
    let default_locale = m.installer_defaults.as_ref().and_then(|d| d.installer_locale.as_ref());
    let default_type = m.installer_defaults.as_ref().and_then(|d| d.installer_type.as_ref());
    let default_scope = shared_scope(m);
    let default_ub = m.installer_defaults.as_ref().and_then(|d| d.upgrade_behavior.as_ref());
    let default_er = m.installer_defaults.as_ref().and_then(|d| d.elevation_requirement.as_ref());
    let default_modes = m.installer_defaults.as_ref().and_then(|d| d.install_modes.as_ref());
    let default_switches = shared_switches(m);

    content.push_str("Installers:\n");

    for inst in &m.installers {
        content.push_str(&format!(
            "- Architecture: {}\n",
            format_yaml_scalar(&inst.architecture)
        ));
        // Only write per-installer fields if they differ from defaults
        if let Some(ref installer_locale) = inst.installer_locale {
            if !installer_locale.is_empty() && Some(installer_locale) != default_locale {
                content.push_str(&format!(
                    "  InstallerLocale: {}\n",
                    format_yaml_scalar(installer_locale)
                ));
            }
        }
        let type_differs = default_type.map_or(true, |dt| !dt.eq_ignore_ascii_case(&inst.installer_type));
        if type_differs {
            content.push_str(&format!(
                "  InstallerType: {}\n",
                format_yaml_scalar(&inst.installer_type)
            ));
        }
        content.push_str(&format!(
            "  InstallerUrl: {}\n",
            format_yaml_scalar(&inst.installer_url)
        ));
        content.push_str(&format!("  InstallerSha256: {}\n", inst.installer_sha256));

        if let Some(ref nit) = inst.nested_installer_type {
            if !nit.is_empty() {
                content.push_str(&format!("  NestedInstallerType: {}\n", format_yaml_scalar(nit)));
            }
        }
        if let Some(ref nif_list) = inst.nested_installer_files {
            if !nif_list.is_empty() {
                content.push_str("  NestedInstallerFiles:\n");
                for nif in nif_list {
                    content.push_str(&format!("  - RelativeFilePath: {}\n", format_yaml_scalar(&nif.relative_file_path)));
                    if let Some(ref alias) = nif.portable_command_alias {
                        if !alias.is_empty() {
                            content.push_str(&format!("    PortableCommandAlias: {}\n", format_yaml_scalar(alias)));
                        }
                    }
                }
            }
        }

        if let Some(ref scope) = inst.scope {
            if !scope.is_empty() && Some(scope) != default_scope {
                content.push_str(&format!("  Scope: {}\n", format_yaml_scalar(scope)));
            }
        }
        if let Some(ref sig) = inst.signature_sha256 {
            if !sig.is_empty() {
                content.push_str(&format!("  SignatureSha256: {}\n", sig));
            }
        }
        if let Some(ref pc) = inst.product_code {
            if !pc.is_empty() {
                content.push_str(&format!("  ProductCode: {}\n", format_yaml_scalar(pc)));
            }
        }
        if let Some(ref ub) = inst.upgrade_behavior {
            if !ub.is_empty() && Some(ub) != default_ub {
                content.push_str(&format!(
                    "  UpgradeBehavior: {}\n",
                    format_yaml_scalar(ub)
                ));
            }
        }
        if let Some(ref er) = inst.elevation_requirement {
            if !er.is_empty() && Some(er) != default_er {
                content.push_str(&format!(
                    "  ElevationRequirement: {}\n",
                    format_yaml_scalar(er)
                ));
            }
        }
        if let Some(ref modes) = inst.install_modes {
            if !modes.is_empty() && Some(modes) != default_modes {
                content.push_str("  InstallModes:\n");
                for mode in modes {
                    content.push_str(&format!("    - {}\n", format_yaml_scalar(mode)));
                }
            }
        }

        // Only write per-installer switches if they differ from defaults
        if let Some(ref switches) = inst.installer_switches {
            let same = default_switches.is_some_and(|shared| shared.entries().eq(switches.entries()));
            if !same {
                content.push_str(&format_switches("  ", switches));
            }
        }
        if let Some(ref carried) = inst.carried_fields {
            content.push_str(&carried.to_yaml("  "));
        }
    }

    content.push_str(&format_yaml_field("ManifestType", "installer"));
    content.push_str(&format_yaml_field("ManifestVersion", MANIFEST_SCHEMA_VERSION));

    YamlFile {
        file_name: format!("{}.installer.yaml", m.package_identifier),
        content,
    }
}

fn generate_locale_yaml(m: &ManifestData) -> YamlFile {
    let l = &m.locale;
    let mut content = schema_header("defaultLocale");
    content.push_str(&format_yaml_field("PackageIdentifier", &m.package_identifier));
    content.push_str(&format_yaml_field("PackageVersion", &m.package_version));
    content.push_str(&format_yaml_field("PackageLocale", &l.package_locale));
    content.push_str(&format_yaml_field("Publisher", &l.publisher));

    content.push_str(&opt_field("PublisherUrl", &l.publisher_url));
    content.push_str(&opt_field("PublisherSupportUrl", &l.publisher_support_url));
    content.push_str(&opt_field("PrivacyUrl", &l.privacy_url));
    content.push_str(&opt_field("Author", &l.author));
    content.push_str(&format_yaml_field("PackageName", &l.package_name));
    content.push_str(&opt_field("ReleaseDate", &l.release_date));
    content.push_str(&opt_field("PackageUrl", &l.package_url));
    content.push_str(&format_yaml_field("License", &l.license));
    content.push_str(&opt_field("LicenseUrl", &l.license_url));
    content.push_str(&opt_field("Copyright", &l.copyright));
    content.push_str(&opt_field("CopyrightUrl", &l.copyright_url));
    content.push_str(&format_yaml_field("ShortDescription", &l.short_description));
    content.push_str(&opt_field("Description", &l.description));
    content.push_str(&opt_field("Moniker", &l.moniker));

    if let Some(ref tags) = l.tags {
        if !tags.is_empty() {
            content.push_str("Tags:\n");
            for tag in tags {
                content.push_str(&format!("- {}\n", format_yaml_scalar(tag)));
            }
        }
    }

    content.push_str(&opt_field("ReleaseNotes", &l.release_notes));
    content.push_str(&opt_field("ReleaseNotesUrl", &l.release_notes_url));
    if let Some(ref carried) = l.carried_fields {
        content.push_str(&carried.to_yaml());
    }
    content.push_str(&format_yaml_field("ManifestType", "defaultLocale"));
    content.push_str(&format_yaml_field("ManifestVersion", MANIFEST_SCHEMA_VERSION));

    YamlFile {
        file_name: format!(
            "{}.locale.{}.yaml",
            m.package_identifier, l.package_locale
        ),
        content,
    }
}

fn generate_additional_locale_yaml(m: &ManifestData, l: &LocaleData) -> YamlFile {
    let mut content = schema_header("locale");
    content.push_str(&format_yaml_field("PackageIdentifier", &m.package_identifier));
    content.push_str(&format_yaml_field("PackageVersion", &m.package_version));
    content.push_str(&format_yaml_field("PackageLocale", &l.package_locale));
    content.push_str(&inherited_field("Publisher", &l.publisher));

    content.push_str(&opt_field("PublisherUrl", &l.publisher_url));
    content.push_str(&opt_field("PublisherSupportUrl", &l.publisher_support_url));
    content.push_str(&opt_field("PrivacyUrl", &l.privacy_url));
    content.push_str(&opt_field("Author", &l.author));
    content.push_str(&inherited_field("PackageName", &l.package_name));
    content.push_str(&opt_field("ReleaseDate", &l.release_date));
    content.push_str(&opt_field("PackageUrl", &l.package_url));
    content.push_str(&inherited_field("License", &l.license));
    content.push_str(&opt_field("LicenseUrl", &l.license_url));
    content.push_str(&opt_field("Copyright", &l.copyright));
    content.push_str(&opt_field("CopyrightUrl", &l.copyright_url));
    content.push_str(&inherited_field("ShortDescription", &l.short_description));
    content.push_str(&opt_field("Description", &l.description));

    if let Some(ref tags) = l.tags {
        if !tags.is_empty() {
            content.push_str("Tags:\n");
            for tag in tags {
                content.push_str(&format!("- {}\n", format_yaml_scalar(tag)));
            }
        }
    }

    content.push_str(&opt_field("ReleaseNotes", &l.release_notes));
    content.push_str(&opt_field("ReleaseNotesUrl", &l.release_notes_url));
    if let Some(ref carried) = l.carried_fields {
        content.push_str(&carried.to_yaml());
    }
    content.push_str(&format_yaml_field("ManifestType", "locale"));
    content.push_str(&format_yaml_field("ManifestVersion", MANIFEST_SCHEMA_VERSION));

    YamlFile {
        file_name: format!(
            "{}.locale.{}.yaml",
            m.package_identifier, l.package_locale
        ),
        content,
    }
}

pub fn generate_yaml(manifest: &ManifestData) -> Vec<YamlFile> {
    let mut files = vec![
        generate_version_yaml(manifest),
        generate_installer_yaml(manifest),
        generate_locale_yaml(manifest),
    ];

    if let Some(ref locales) = manifest.additional_locales {
        for locale in locales {
            files.push(generate_additional_locale_yaml(manifest, locale));
        }
    }

    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(defaults: &str, installers: &str) -> ManifestData {
        let json = format!(
            r#"{{"packageIdentifier":"A.B","packageVersion":"1","defaultLocale":"en-US","minimumOSVersion":"10.0.0.0",
                "installerDefaults":{defaults},"installers":[{installers}],
                "locale":{{"packageLocale":"en-US","publisher":"A","packageName":"B","license":"MIT","shortDescription":"C"}}}}"#
        );
        serde_json::from_str(&json).unwrap()
    }

    fn installer(installer_type: &str, extra: &str) -> String {
        format!(
            r#"{{"architecture":"x64","installerType":"{installer_type}","installerUrl":"https://e.com/a","installerSha256":"0"{extra}}}"#
        )
    }

    fn body(m: &ManifestData) -> String {
        let yaml = generate_installer_yaml(m).content;
        let start = yaml.find("MinimumOSVersion").unwrap();
        yaml[start..yaml.find("ManifestType").unwrap()].to_string()
    }

    #[test]
    fn arguments_are_written_exactly_as_shown() {
        let entry = installer(
            "inno",
            r#","scope":"user","installerSwitches":{"silent":"/SP- /VERYSILENT","silentWithProgress":"","custom":"/CURRENTUSER"},
               "scopeSwitches":{"user":"/CURRENTUSER","machine":"/ALLUSERS"},"switchNote":"guessed""#,
        );
        assert_eq!(
            body(&manifest("null", &entry)),
            "MinimumOSVersion: 10.0.0.0\nInstallers:\n- Architecture: x64\n  InstallerType: inno\n  InstallerUrl: https://e.com/a\n  InstallerSha256: 0\n  Scope: user\n  InstallerSwitches:\n    Silent: /SP- /VERYSILENT\n    Custom: /CURRENTUSER\n"
        );
        // Nothing is added behind the user's back.
        assert!(!body(&manifest("null", &installer("exe", ""))).contains("/S"));
    }

    #[test]
    fn shared_values_stay_at_the_top_only_when_every_installer_has_its_own() {
        let defaults = r#"{"scope":"machine","installerSwitches":{"silent":"/q","custom":"/x"}}"#;
        let same = installer("exe", r#","scope":"machine","installerSwitches":{"silent":"/q","custom":"/x"}"#);
        let yaml = body(&manifest(defaults, &same));
        assert!(yaml.contains("\nScope: machine\nInstallerSwitches:\n  Silent: /q\n  Custom: /x\nInstallers:"), "{yaml}");
        assert!(!yaml.contains("  Scope") && !yaml.contains("    Silent"), "{yaml}");

        // Scope and Custom were cleared for one installer: it must not inherit them again.
        let cleared = installer("exe", r#","installerSwitches":{"silent":"/q"}"#);
        let yaml = body(&manifest(defaults, &format!("{same},{cleared}")));
        assert!(!yaml.contains("\nScope") && !yaml.contains("\nInstallerSwitches"), "{yaml}");
        assert_eq!(yaml.matches("  Scope: machine").count(), 1, "{yaml}");
        assert_eq!(yaml.matches("    Silent: /q").count(), 2, "{yaml}");
        assert_eq!(yaml.matches("    Custom: /x").count(), 1, "{yaml}");
    }
}
