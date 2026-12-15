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

fn filled(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

fn needs_yaml_quotes(value: &str) -> bool {
    if value.is_empty() || value.trim() != value {
        return true;
    }

    let is_word = ["null", "~", "true", "false", "yes", "no", "on", "off"].iter().any(|w| value.eq_ignore_ascii_case(w));
    is_word
        || value.starts_with(|c| "-?:,[]{}#&*!|>@`\"'".contains(c))
        || value.contains(": ")
        || value.contains(" #")
        || value.ends_with(':')
        || value.contains(|c: char| c.is_control())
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

/// A field of the manifest itself, left out when it is empty.
fn opt_field(key: &str, value: &Option<String>) -> String {
    filled(value).map(|value| format_yaml_field(key, value)).unwrap_or_default()
}

/// A field on one line, further in. Left out without a value.
fn line(start: &str, key: &str, value: Option<&str>) -> String {
    value.map(|value| format!("{start}{key}: {}\n", format_yaml_scalar(value))).unwrap_or_default()
}

fn list(indent: &str, key: &str, items: &Option<Vec<String>>) -> String {
    let Some(items) = items.as_ref().filter(|items| !items.is_empty()) else {
        return String::new();
    };
    let items: String = items.iter().map(|item| format!("{indent}- {}\n", format_yaml_scalar(item))).collect();
    format!("{indent}{key}:\n{items}")
}

/// A file of the manifest, around what is special to its kind.
fn yaml_file(m: &ManifestData, kind: &str, name: &str, fields: &str) -> YamlFile {
    let schema = MANIFEST_SCHEMA_VERSION;
    let id = &m.package_identifier;
    YamlFile {
        file_name: format!("{id}{name}.yaml"),
        content: [
            &format!("# yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.{schema}.schema.json\n\n"),
            &format_yaml_field("PackageIdentifier", id),
            &format_yaml_field("PackageVersion", &m.package_version),
            fields,
            &format_yaml_field("ManifestType", kind),
            &format_yaml_field("ManifestVersion", schema),
        ]
        .concat(),
    }
}

fn format_switches(indent: &str, switches: &InstallerSwitches) -> String {
    if switches.is_empty() {
        return String::new();
    }
    let start = format!("{indent}  ");
    let lines: String = switches.entries().map(|(key, value)| line(&start, key, Some(value))).collect();
    format!("{indent}InstallerSwitches:\n{lines}")
}

/// winget gives an installer every top-level value it does not set itself. A top-level value
/// is only kept when all installers have one of their own: what the app shows for an installer
/// is then what winget uses, also after a value was cleared.
fn shared_scope(m: &ManifestData) -> Option<&str> {
    let scope = filled(&m.installer_defaults.as_ref()?.scope)?;
    m.installers.iter().all(|i| filled(&i.scope).is_some()).then_some(scope)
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
    let scope = shared_scope(m);
    let switches = shared_switches(m);
    let shared = m.installer_defaults.as_ref();

    let mut out = opt_field("MinimumOSVersion", &m.minimum_os_version);
    if let Some(shared) = shared {
        out += &opt_field("InstallerLocale", &shared.installer_locale);
        out += &opt_field("InstallerType", &shared.installer_type);
        out += &line("", "Scope", scope);
        out += &opt_field("UpgradeBehavior", &shared.upgrade_behavior);
        out += &opt_field("ElevationRequirement", &shared.elevation_requirement);
        out += &list("", "InstallModes", &shared.install_modes);
        out += &switches.map(|switches| format_switches("", switches)).unwrap_or_default();
        out += &shared.carried_fields.as_ref().map(|fields| fields.to_yaml("")).unwrap_or_default();
    }

    out += "Installers:\n";
    for installer in &m.installers {
        // What is the same for all installers is not repeated.
        let own = |value, shared: Option<&Option<String>>| {
            filled(value).filter(|value| Some(*value) != shared.and_then(|shared| shared.as_deref()))
        };
        let same_type = shared
            .and_then(|shared| shared.installer_type.as_ref())
            .is_some_and(|shared| shared.eq_ignore_ascii_case(&installer.installer_type));

        out += &line("- ", "Architecture", Some(&installer.architecture));
        out += &line("  ", "InstallerLocale", own(&installer.installer_locale, shared.map(|s| &s.installer_locale)));
        out += &line("  ", "InstallerType", (!same_type).then_some(&installer.installer_type));
        out += &line("  ", "InstallerUrl", Some(&installer.installer_url));
        out += &line("  ", "InstallerSha256", Some(&installer.installer_sha256));
        out += &line("  ", "NestedInstallerType", filled(&installer.nested_installer_type));
        if let Some(files) = installer.nested_installer_files.as_ref().filter(|files| !files.is_empty()) {
            out += "  NestedInstallerFiles:\n";
            for file in files {
                out += &line("  - ", "RelativeFilePath", Some(&file.relative_file_path));
                out += &line("    ", "PortableCommandAlias", filled(&file.portable_command_alias));
            }
        }
        out += &line("  ", "Scope", filled(&installer.scope).filter(|own| Some(*own) != scope));
        out += &line("  ", "SignatureSha256", filled(&installer.signature_sha256));
        out += &line("  ", "ProductCode", filled(&installer.product_code));
        out += &line("  ", "UpgradeBehavior", own(&installer.upgrade_behavior, shared.map(|s| &s.upgrade_behavior)));
        out += &line(
            "  ",
            "ElevationRequirement",
            own(&installer.elevation_requirement, shared.map(|s| &s.elevation_requirement)),
        );
        if shared.is_none_or(|shared| shared.install_modes != installer.install_modes) {
            out += &list("  ", "InstallModes", &installer.install_modes);
        }
        if let Some(own) = &installer.installer_switches {
            if !switches.is_some_and(|shared| shared.entries().eq(own.entries())) {
                out += &format_switches("  ", own);
            }
        }
        out += &installer.carried_fields.as_ref().map(|fields| fields.to_yaml("  ")).unwrap_or_default();
    }
    yaml_file(m, "installer", ".installer", &out)
}

/// `kind` is `defaultLocale` or `locale`.
fn generate_locale_yaml(m: &ManifestData, l: &LocaleData, kind: &str) -> YamlFile {
    let is_default = kind == "defaultLocale";
    // Only the default locale has to have these texts: the others inherit them from there.
    let required = |key, value: &str| match is_default || !value.trim().is_empty() {
        true => format_yaml_field(key, value),
        false => String::new(),
    };
    let fields = [
        format_yaml_field("PackageLocale", &l.package_locale),
        required("Publisher", &l.publisher),
        opt_field("PublisherUrl", &l.publisher_url),
        opt_field("PublisherSupportUrl", &l.publisher_support_url),
        opt_field("PrivacyUrl", &l.privacy_url),
        opt_field("Author", &l.author),
        required("PackageName", &l.package_name),
        opt_field("ReleaseDate", &l.release_date),
        opt_field("PackageUrl", &l.package_url),
        required("License", &l.license),
        opt_field("LicenseUrl", &l.license_url),
        opt_field("Copyright", &l.copyright),
        opt_field("CopyrightUrl", &l.copyright_url),
        required("ShortDescription", &l.short_description),
        opt_field("Description", &l.description),
        if is_default { opt_field("Moniker", &l.moniker) } else { String::new() },
        list("", "Tags", &l.tags),
        opt_field("ReleaseNotes", &l.release_notes),
        opt_field("ReleaseNotesUrl", &l.release_notes_url),
        l.carried_fields.as_ref().map(LocaleFields::to_yaml).unwrap_or_default(),
    ];
    yaml_file(m, kind, &format!(".locale.{}", l.package_locale), &fields.concat())
}

pub fn generate_yaml(m: &ManifestData) -> Vec<YamlFile> {
    let mut files = vec![
        yaml_file(m, "version", "", &format_yaml_field("DefaultLocale", &m.default_locale)),
        generate_installer_yaml(m),
        generate_locale_yaml(m, &m.locale, "defaultLocale"),
    ];
    files.extend(m.additional_locales.iter().flatten().map(|locale| generate_locale_yaml(m, locale, "locale")));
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
