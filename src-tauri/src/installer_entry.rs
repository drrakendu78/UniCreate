//! Builds the manifest entry of an installer: its type, scope and arguments, from what was
//! found in the file, what the user picked and, for an update, the previous version.

use serde::Deserialize;

use crate::github::ExistingInstallerTemplate;
use crate::hash::HashResult;
use crate::installer_analysis::{InstallerAnalysis, SCOPE_MACHINE, SCOPE_USER};
use crate::yaml_generator::{InstallerEntry, InstallerSwitches, NestedInstallerFile, SwitchNote};

/// The fields of the "Add installers" form.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryOptions {
    pub architecture: String,
    pub installer_type: String,
    /// The user picked the value for this installer: it is not just what the form shows.
    pub architecture_chosen: bool,
    pub installer_type_chosen: bool,
    pub nested_installer_type: String,
    pub nested_relative_file_path: String,
    pub nested_portable_alias: String,
    /// Installers of the previous version. Empty for a new package.
    #[serde(default)]
    pub templates: Vec<ExistingInstallerTemplate>,
}

/// File kind shared by several installer types.
fn family(installer_type: &str) -> &str {
    match installer_type {
        "exe" | "inno" | "nullsoft" | "burn" | "portable" => "exe",
        "msi" | "wix" => "msi",
        other => other,
    }
}

/// Types that say which tool built the installer, and so which arguments it takes.
fn is_setup_tool(installer_type: &str) -> bool {
    matches!(installer_type, "inno" | "nullsoft" | "burn")
}

fn text(value: &str) -> Option<String> {
    Some(value.trim().to_string()).filter(|v| !v.is_empty())
}

fn resolve_type(hash: &HashResult, analysis: &InstallerAnalysis, options: &EntryOptions) -> String {
    let by_name = hash.detected_type.as_deref();
    let by_content = analysis.technology.as_deref();
    let detected = by_name.or(by_content).unwrap_or(&options.installer_type);

    if options.installer_type_chosen && family(&options.installer_type) == family(detected) {
        return options.installer_type.clone();
    }
    match by_content {
        // A portable program may be built with a setup tool: the name tells them apart.
        Some(tool) if detected != "portable" && family(tool) == family(detected) => tool.to_string(),
        _ => detected.to_string(),
    }
}

/// Arguments for an unattended installation that does not restart the computer.
/// These are the ones winget uses itself when a manifest has none (GetDefaultKnownSwitches in
/// winget-cli), except for `exe`, for which winget knows none.
fn unattended_switches(
    installer_type: &str,
    analysis: &InstallerAnalysis,
) -> (Option<InstallerSwitches>, Option<SwitchNote>) {
    let switches = |silent: &str, progress: &str| {
        Some(InstallerSwitches {
            silent: Some(silent.to_string()),
            silent_with_progress: Some(progress.to_string()),
            ..Default::default()
        })
    };

    // "exe" also covers an installer whose tool is known but that is listed as exe.
    let tool = match (installer_type, analysis.technology.as_deref()) {
        ("exe", Some(tool)) => tool,
        _ => installer_type,
    };
    match tool {
        "msi" | "wix" | "burn" => (switches("/quiet /norestart", "/passive /norestart"), None),
        "inno" => (
            switches(
                "/SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART",
                "/SP- /SILENT /SUPPRESSMSGBOXES /NORESTART",
            ),
            None,
        ),
        "nullsoft" => match &analysis.nsis_norestart {
            Some(norestart) => {
                let silent = format!("/S {norestart}");
                (switches(&silent, &silent), None)
            }
            None => (switches("/S", "/S"), Some(SwitchNote::NoRestartArgument)),
        },
        "exe" => (switches("/S", "/S"), Some(SwitchNote::Guessed)),
        // msix, portable programs, fonts and archives are not started with arguments.
        _ => (None, None),
    }
}

/// The installer of the previous version that `entry` replaces. A package often has one for
/// the user and one for the machine: the scope found in the file tells them apart.
fn pick_template<'a>(
    templates: &'a [ExistingInstallerTemplate],
    entry: &InstallerEntry,
) -> Option<&'a ExistingInstallerTemplate> {
    let same_arch = |t: &ExistingInstallerTemplate| t.architecture == entry.architecture;
    let same_type = |t: &ExistingInstallerTemplate| {
        t.installer_type.as_deref().is_none_or(|own| own == entry.installer_type)
    };
    let same_family = |t: &ExistingInstallerTemplate| {
        t.installer_type.as_deref().is_none_or(|own| family(own) == family(&entry.installer_type))
    };
    let first = |matches: &dyn Fn(&ExistingInstallerTemplate) -> bool| {
        templates
            .iter()
            .filter(|t| matches(t))
            .min_by_key(|t| entry.scope.is_some() && t.scope != entry.scope)
    };

    first(&|t| same_arch(t) && same_type(t))
        .or_else(|| first(&|t| same_arch(t) && same_family(t)))
        .or_else(|| first(&same_arch))
        .or_else(|| first(&|t| t.installer_type.as_deref() == Some(&entry.installer_type)))
        .or_else(|| first(&|_| true))
}

/// The previous version's values win: people have checked them. Missing ones are filled in.
fn apply_template(entry: &mut InstallerEntry, template: &ExistingInstallerTemplate, options: &EntryOptions) {
    entry.installer_locale = template.installer_locale.clone();
    entry.install_modes = template.install_modes.clone();
    entry.upgrade_behavior = template.upgrade_behavior.clone();
    entry.elevation_requirement = template.elevation_requirement.clone();

    entry.scope = template.scope.clone().or(entry.scope.take());

    // Built with another tool than last time, or another kind of file: the old arguments
    // would be wrong.
    let another_tool = template.installer_type.as_deref().is_some_and(|old_type| {
        family(old_type) != family(&entry.installer_type)
            || (is_setup_tool(old_type)
                && is_setup_tool(&entry.installer_type)
                && old_type != entry.installer_type)
    });
    entry.carried_fields = template
        .carried_fields
        .clone()
        .and_then(|carried| carried.for_installer(template.architecture == entry.architecture, !another_tool))
        .and_then(|carried| match entry.nested_installer_files {
            Some(_) => carried.without_nested_installer(),
            None => Some(carried),
        });
    if another_tool {
        return;
    }
    if let Some(old_type) = template.installer_type.as_deref() {
        if !options.installer_type_chosen {
            entry.installer_type = old_type.to_string();
        }
    }
    let Some(old) = &template.installer_switches else {
        return;
    };
    if old.silent.is_some() {
        entry.switch_note = None;
    }
    let found = entry.installer_switches.take().unwrap_or_default();
    entry.installer_switches = Some(InstallerSwitches {
        silent: old.silent.clone().or(found.silent),
        silent_with_progress: old.silent_with_progress.clone().or(found.silent_with_progress),
        ..old.clone()
    })
    .filter(|switches| !switches.is_empty());
}

/// Sets the scope and, when the installer has arguments to choose it, the matching one.
pub fn set_scope(entry: &mut InstallerEntry, scope: Option<&str>) {
    let scope = scope.filter(|s| matches!(*s, SCOPE_USER | SCOPE_MACHINE));
    entry.scope = scope.map(str::to_string);

    let Some(arguments) = entry.scope_switches.clone() else {
        return;
    };
    let mut switches = entry.installer_switches.take().unwrap_or_default();
    let custom = switches.custom.take().unwrap_or_default();
    let wanted = match scope {
        Some(SCOPE_USER) => Some(arguments.user.as_str()),
        Some(_) => Some(arguments.machine.as_str()),
        None => None,
    };
    let is_scope_argument = |part: &str| {
        part.eq_ignore_ascii_case(&arguments.user) || part.eq_ignore_ascii_case(&arguments.machine)
    };
    let kept = custom.split(' ').filter(|part| !is_scope_argument(part));
    switches.custom = text(&wanted.into_iter().chain(kept).collect::<Vec<_>>().join(" "));
    entry.installer_switches = Some(switches).filter(|s| !s.is_empty());
}

/// `analysis` describes the file itself or, for an archive, the installer inside it.
pub fn build_entry(
    url: &str,
    hash: &HashResult,
    analysis: &InstallerAnalysis,
    options: &EntryOptions,
) -> InstallerEntry {
    let file_analysis = &hash.analysis;
    let installer_type = resolve_type(hash, file_analysis, options);
    let architecture = if options.architecture_chosen {
        None
    } else {
        hash.detected_arch.clone().or_else(|| analysis.architecture.clone())
    }
    .unwrap_or_else(|| options.architecture.clone());

    let nested_path = text(&options.nested_relative_file_path).filter(|_| installer_type == "zip");
    let nested_type = nested_path.as_ref().map(|_| match analysis.technology.as_deref() {
        Some(tool) if options.nested_installer_type == family(tool) => tool.to_string(),
        _ => options.nested_installer_type.clone(),
    });
    let started_type = nested_type.as_deref().unwrap_or(&installer_type);
    let (installer_switches, switch_note) = unattended_switches(started_type, analysis);
    let takes_arguments = installer_switches.is_some();

    let mut entry = InstallerEntry {
        architecture,
        nested_installer_files: nested_path.map(|path| {
            vec![NestedInstallerFile {
                relative_file_path: path,
                portable_command_alias: text(&options.nested_portable_alias)
                    .filter(|_| started_type == "portable"),
            }]
        }),
        nested_installer_type: nested_type.clone(),
        installer_type,
        installer_locale: None,
        installer_url: url.to_string(),
        installer_sha256: hash.sha256.clone(),
        scope: analysis.scope.clone().filter(|_| takes_arguments),
        installer_switches,
        install_modes: None,
        signature_sha256: hash.signature_sha256.clone(),
        product_code: None,
        upgrade_behavior: None,
        elevation_requirement: None,
        carried_fields: None,
        scope_switches: analysis.scope_switches.clone().filter(|_| takes_arguments),
        switch_note,
        original_url: None,
        url_may_change: false,
    };

    if let Some(template) = pick_template(&options.templates, &entry) {
        apply_template(&mut entry, template, options);
    }

    // The previous version's own arguments are left as they are.
    let has_custom = entry.installer_switches.as_ref().is_some_and(|s| s.custom.is_some());
    if !has_custom {
        let scope = entry.scope.clone();
        set_scope(&mut entry, scope.as_deref());
    }
    entry
}

/// For each installer, whether another one has the same architecture, type and scope.
pub fn find_duplicates(installers: &[InstallerEntry]) -> Vec<bool> {
    let key = |i: &InstallerEntry| {
        (i.architecture.clone(), i.installer_type.clone(), i.scope.clone().unwrap_or_default())
    };
    installers
        .iter()
        .map(|installer| installers.iter().filter(|other| key(other) == key(installer)).count() > 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml_generator::ScopeSwitches;

    fn hash(name: &str, analysis: InstallerAnalysis) -> HashResult {
        HashResult::for_test(name, analysis)
    }

    fn found(tool: &str, scope: Option<&str>, both: Option<(&str, &str)>) -> InstallerAnalysis {
        InstallerAnalysis {
            technology: Some(tool.into()),
            scope: scope.map(Into::into),
            scope_switches: both.map(|(user, machine)| ScopeSwitches {
                user: user.into(),
                machine: machine.into(),
            }),
            ..Default::default()
        }
    }

    fn form() -> EntryOptions {
        EntryOptions {
            architecture: "x64".into(),
            installer_type: "exe".into(),
            nested_installer_type: "exe".into(),
            ..Default::default()
        }
    }

    fn entry(name: &str, analysis: InstallerAnalysis, options: &EntryOptions) -> InstallerEntry {
        build_entry("https://example.com/x", &hash(name, analysis.clone()), &analysis, options)
    }

    fn silent(entry: &InstallerEntry) -> Option<&str> {
        entry.installer_switches.as_ref()?.silent.as_deref()
    }

    fn custom(entry: &InstallerEntry) -> Option<&str> {
        entry.installer_switches.as_ref()?.custom.as_deref()
    }

    fn template(installer_type: &str, switches: InstallerSwitches) -> ExistingInstallerTemplate {
        ExistingInstallerTemplate {
            architecture: "x64".into(),
            installer_type: Some(installer_type.into()),
            installer_locale: None,
            scope: Some(SCOPE_MACHINE.into()),
            installer_switches: Some(switches).filter(|s| !s.is_empty()),
            install_modes: None,
            product_code: None,
            upgrade_behavior: Some("install".into()),
            elevation_requirement: None,
            carried_fields: None,
        }
    }

    #[test]
    fn each_tool_gets_its_arguments() {
        let e = entry("setup.exe", found("inno", Some("user"), Some(("/CURRENTUSER", "/ALLUSERS"))), &form());
        assert_eq!(e.installer_type, "inno");
        assert_eq!(e.scope.as_deref(), Some("user"));
        assert_eq!(silent(&e), Some("/SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART"));
        assert_eq!(custom(&e), Some("/CURRENTUSER"));
        assert_eq!(e.switch_note, None);

        let e = entry("app.msi", found("wix", Some("machine"), None), &form());
        assert_eq!((e.installer_type.as_str(), silent(&e)), ("wix", Some("/quiet /norestart")));
        assert_eq!(custom(&e), None);

        let mut nsis = found("nullsoft", Some("machine"), None);
        let e = entry("setup.exe", nsis.clone(), &form());
        assert_eq!((silent(&e), e.switch_note), (Some("/S"), Some(SwitchNote::NoRestartArgument)));
        nsis.nsis_norestart = Some("/NORESTART".into());
        let e = entry("setup.exe", nsis, &form());
        assert_eq!((silent(&e), e.switch_note), (Some("/S /NORESTART"), None));

        let e = entry("setup.exe", found("exe", None, None), &form());
        assert_eq!((silent(&e), e.switch_note), (Some("/S"), Some(SwitchNote::Guessed)));
    }

    #[test]
    fn files_that_take_no_arguments_get_none() {
        for (name, tool) in [("app.msix", None), ("font.ttf", None), ("app-portable.exe", Some("nullsoft")), ("a.zip", None)] {
            let analysis = InstallerAnalysis {
                technology: tool.map(Into::into),
                scope: Some("user".into()),
                ..Default::default()
            };
            let e = entry(name, analysis, &form());
            assert_eq!((e.installer_switches, e.scope, e.switch_note), (None, None, None), "{name}");
        }
    }

    #[test]
    fn a_type_the_user_picked_is_kept_when_it_fits_the_file() {
        let mut options = form();
        options.installer_type_chosen = true;
        options.installer_type = "portable".into();
        assert_eq!(entry("a.exe", found("exe", None, None), &options).installer_type, "portable");
        options.installer_type = "exe".into();
        let e = entry("a.exe", found("inno", None, None), &options);
        assert_eq!(e.installer_type, "exe");
        assert_eq!(silent(&e), Some("/SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART"));
        options.installer_type = "msi".into();
        assert_eq!(entry("a.exe", found("inno", None, None), &options).installer_type, "inno");
    }

    #[test]
    fn architecture_comes_from_the_user_then_the_name_then_the_file() {
        let mut msi = found("msi", None, None);
        msi.architecture = Some("x86".into());
        let mut options = form();
        assert_eq!(entry("app.msi", msi.clone(), &options).architecture, "x86");
        assert_eq!(entry("app-arm64.msi", msi.clone(), &options).architecture, "arm64");
        options.architecture_chosen = true;
        options.architecture = "neutral".into();
        assert_eq!(entry("app-arm64.msi", msi, &options).architecture, "neutral");
    }

    #[test]
    fn an_archive_uses_the_installer_inside() {
        let mut options = form();
        options.nested_relative_file_path = "dir/setup.exe".into();
        let inner = found("nullsoft", Some("user"), None);
        let e = build_entry("u", &hash("a.zip", Default::default()), &inner, &options);
        assert_eq!(e.installer_type, "zip");
        assert_eq!(e.nested_installer_type.as_deref(), Some("nullsoft"));
        assert_eq!((silent(&e), e.scope.as_deref()), (Some("/S"), Some("user")));

        options.nested_installer_type = "portable".into();
        options.nested_portable_alias = "app".into();
        let e = build_entry("u", &hash("a.zip", Default::default()), &inner, &options);
        assert_eq!((silent(&e), e.scope.as_deref()), (None, None));
        assert_eq!(e.nested_installer_files.unwrap()[0].portable_command_alias.as_deref(), Some("app"));
    }

    #[test]
    fn the_previous_version_wins_and_gaps_are_filled() {
        let mut options = form();
        options.templates = vec![template(
            "inno",
            InstallerSwitches { custom: Some("/MERGETASKS=!runcode".into()), ..Default::default() },
        )];
        let e = entry("setup.exe", found("inno", Some("user"), Some(("/CURRENTUSER", "/ALLUSERS"))), &options);
        assert_eq!(e.scope.as_deref(), Some("machine"));
        assert_eq!(custom(&e), Some("/MERGETASKS=!runcode"));
        assert_eq!(silent(&e), Some("/SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART"));
        assert_eq!(e.upgrade_behavior.as_deref(), Some("install"));

        // Listed as exe before: its type and arguments stay, and are no longer a guess.
        options.templates = vec![template(
            "exe",
            InstallerSwitches { silent: Some("--quiet".into()), ..Default::default() },
        )];
        let e = entry("setup.exe", found("exe", None, None), &options);
        assert_eq!((e.installer_type.as_str(), silent(&e), e.switch_note), ("exe", Some("--quiet"), None));
    }

    #[test]
    fn arguments_of_another_tool_are_not_reused() {
        let mut options = form();
        options.templates = vec![template(
            "inno",
            InstallerSwitches { silent: Some("/VERYSILENT /OLD".into()), custom: Some("/ALLUSERS".into()), ..Default::default() },
        )];
        let e = entry("setup.exe", found("nullsoft", Some("user"), None), &options);
        assert_eq!((e.installer_type.as_str(), silent(&e), custom(&e)), ("nullsoft", Some("/S"), None));
        let e = entry("setup.msi", found("wix", Some("user"), None), &options);
        assert_eq!((e.installer_type.as_str(), silent(&e)), ("wix", Some("/quiet /norestart")));
    }

    #[test]
    fn changing_the_scope_swaps_its_argument() {
        let mut e = entry("setup.exe", found("inno", Some("user"), Some(("/CURRENTUSER", "/ALLUSERS"))), &form());
        e.installer_switches.as_mut().unwrap().custom = Some("/currentuser /DIR=\"a  b\"".into());
        set_scope(&mut e, Some("machine"));
        assert_eq!((e.scope.as_deref(), custom(&e)), (Some("machine"), Some("/ALLUSERS /DIR=\"a  b\"")));
        set_scope(&mut e, None);
        assert_eq!((e.scope.as_deref(), custom(&e)), (None, Some("/DIR=\"a  b\"")));

        // No argument to choose it: only the Scope field changes.
        let mut e = entry("app.msi", found("wix", Some("machine"), None), &form());
        set_scope(&mut e, Some("user"));
        assert_eq!((e.scope.as_deref(), custom(&e)), (Some("user"), None));
    }

    #[test]
    fn duplicates_share_architecture_type_and_scope() {
        let a = entry("a.msi", found("wix", Some("machine"), None), &form());
        let mut b = a.clone();
        assert_eq!(find_duplicates(&[a.clone(), b.clone()]), [true, true]);
        b.scope = Some("user".into());
        assert_eq!(find_duplicates(&[a, b]), [false, false]);
    }

    #[test]
    fn user_and_machine_installers_follow_their_own_previous_one() {
        let with_scope = |scope: &str, custom: &str| ExistingInstallerTemplate {
            scope: Some(scope.into()),
            ..template("burn", InstallerSwitches { custom: Some(custom.into()), ..Default::default() })
        };
        let options = EntryOptions {
            templates: vec![with_scope("user", "/u"), with_scope("machine", "/m")],
            ..form()
        };
        for (scope, argument) in [("user", "/u"), ("machine", "/m")] {
            let e = entry("setup-x64.exe", found("burn", Some(scope), None), &options);
            assert_eq!((e.scope.as_deref(), custom(&e)), (Some(scope), Some(argument)));
        }
        // Nothing found in the file: the first one, as before.
        let e = entry("setup-x64.exe", found("burn", None, None), &options);
        assert_eq!(e.scope.as_deref(), Some("user"));
    }
}
