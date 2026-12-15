//! Works out what an installer is by reading the file: the tool that built it, whether it
//! installs for the machine or for the user, and the arguments that choose between the two.
//!
//! The file is only ever read, never run. It comes from the internet, so every size and
//! offset in it is checked and every parser call is guarded against panics.

use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use crate::yaml_generator::ScopeSwitches;

pub const SCOPE_USER: &str = "user";
pub const SCOPE_MACHINE: &str = "machine";

/// NSIS installers are parsed from memory. Larger ones are still recognised as NSIS, but
/// their script is not read.
const MAX_NSIS_PARSE_SIZE: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallerAnalysis {
    /// winget InstallerType found in the file: inno, nullsoft, burn, wix, msi or exe.
    pub technology: Option<String>,
    /// Only set when the file states it: 32-bit setup programs often install 64-bit apps.
    pub architecture: Option<String>,
    /// "user" or "machine", when the file makes it clear.
    pub scope: Option<String>,
    /// Arguments that choose the scope, when the installer supports both.
    pub scope_switches: Option<ScopeSwitches>,
    /// "Do not restart" argument that an NSIS script handles itself. NSIS has no standard one.
    pub nsis_norestart: Option<String>,
}

/// Never fails: an installer that cannot be read is reported as unknown.
pub fn analyze_file(path: &Path) -> InstallerAnalysis {
    guarded(|| analyze(path).ok()).unwrap_or_default()
}

/// The parsers take untrusted input: treat a panic in one of them as "could not read".
fn guarded<T>(parse: impl FnOnce() -> Option<T>) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(parse)).ok().flatten()
}

fn analyze(path: &Path) -> io::Result<InstallerAnalysis> {
    let mut magic = [0u8; 8];
    File::open(path)?.read_exact(&mut magic)?;

    if magic.starts_with(b"MZ") {
        analyze_exe(path)
    } else if magic == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        Ok(guarded(|| analyze_msi(path).ok()).unwrap_or_default())
    } else {
        Ok(InstallerAnalysis::default())
    }
}

// ── Windows Installer packages ───────────────────────────

fn analyze_msi(path: &Path) -> io::Result<InstallerAnalysis> {
    let mut package = msi::open(path)?;

    let summary = package.summary_info();
    let built_with_wix = summary.creating_application().is_some_and(|app| {
        let app = app.to_ascii_lowercase();
        app.contains("wix") || app.contains("windows installer xml")
    });
    let architecture = match summary.arch().map(str::to_ascii_lowercase).as_deref() {
        Some("intel") => Some("x86"),
        Some("x64") => Some("x64"),
        Some("arm64") => Some("arm64"),
        _ => None,
    };

    let mut all_users = None;
    let mut per_user = None;
    for row in package.select_rows(msi::Select::table("Property"))? {
        let value = row["Value"].as_str().map(|v| v.trim().to_string());
        match row["Property"].as_str() {
            Some("ALLUSERS") => all_users = value,
            Some("MSIINSTALLPERUSER") => per_user = value,
            _ => {}
        }
    }

    // A custom action of type 51 sets a property while installing. When one sets ALLUSERS,
    // the Property table alone does not tell the scope.
    let decided_while_installing = package.has_table("CustomAction")
        && package
            .select_rows(msi::Select::table("CustomAction"))?
            .any(|row| {
                row["Type"].as_int().is_some_and(|kind| kind & 0x3F == 51)
                    && matches!(row["Source"].as_str(), Some("ALLUSERS" | "MSIINSTALLPERUSER"))
            });

    // https://learn.microsoft.com/windows/win32/msi/allusers
    let (scope, scope_switches) = match all_users.as_deref() {
        Some("1") => (Some(SCOPE_MACHINE), None),
        // "2" is a package that supports both: MSIINSTALLPERUSER=1 picks the user.
        Some("2") => (
            Some(if per_user.as_deref() == Some("1") { SCOPE_USER } else { SCOPE_MACHINE }),
            Some(ScopeSwitches {
                user: "MSIINSTALLPERUSER=1".to_string(),
                machine: "ALLUSERS=1".to_string(),
            }),
        ),
        _ if decided_while_installing => (None, None),
        _ => (Some(SCOPE_USER), None),
    };

    Ok(InstallerAnalysis {
        technology: Some(if built_with_wix { "wix" } else { "msi" }.to_string()),
        architecture: architecture.map(str::to_string),
        scope: scope.map(str::to_string),
        scope_switches,
        ..Default::default()
    })
}

// ── Setup programs (.exe) ────────────────────────────────

fn analyze_exe(path: &Path) -> io::Result<InstallerAnalysis> {
    let mut file = File::open(path)?;
    let pe = PeFile::read(&mut file)?;
    let level = pe.execution_level(&mut file);

    let mut analysis = if let Some(section) = pe.section(b".wixburn") {
        analyze_burn(&mut file, section.raw_offset)
    } else if let Some(found) = analyze_nsis(path, &mut file, pe.overlay_offset, level) {
        found
    } else if let Some(found) = guarded(|| analyze_inno(path)) {
        found
    } else {
        InstallerAnalysis {
            technology: Some("exe".to_string()),
            scope: (level == Some(ExecutionLevel::Administrator)).then(|| SCOPE_MACHINE.to_string()),
            ..Default::default()
        }
    };

    // A 64-bit setup program cannot run on x86. A 32-bit one proves nothing.
    if analysis.architecture.is_none() {
        analysis.architecture = match pe.machine {
            0x8664 => Some("x64".to_string()),
            0xAA64 => Some("arm64".to_string()),
            _ => None,
        };
    }
    Ok(analysis)
}

fn analyze_inno(path: &Path) -> Option<InstallerAnalysis> {
    use inno::header::{Architecture, PrivilegeLevel};

    let setup = inno::Inno::new(BufReader::new(File::open(path).ok()?));
    let setup = match setup {
        Ok(setup) => setup,
        Err(inno::error::InnoError::NotInnoFile) => return None,
        // Inno Setup for sure, but a version or variant whose settings cannot be read.
        Err(_) => {
            return Some(InstallerAnalysis {
                technology: Some("inno".to_string()),
                ..Default::default()
            })
        }
    };
    let header = setup.header();

    let scope = match header.privileges_required() {
        PrivilegeLevel::Admin | PrivilegeLevel::PowerUser => Some(SCOPE_MACHINE),
        PrivilegeLevel::Lowest => Some(SCOPE_USER),
        // Installs with whatever rights it was started with.
        PrivilegeLevel::None => None,
    };
    // Allowing the choice in a dialog also allows it on the command line.
    let scope_switches = (!header.privileges_required_overrides_allowed().is_empty()).then(|| {
        ScopeSwitches {
            user: "/CURRENTUSER".to_string(),
            machine: "/ALLUSERS".to_string(),
        }
    });

    let allowed = header.architectures_allowed();
    let architecture = if allowed.intersects(Architecture::X86_OS | Architecture::X86_COMPATIBLE) {
        None
    } else if allowed.intersects(
        Architecture::X64_OS | Architecture::X64_COMPATIBLE | Architecture::WIN64,
    ) {
        Some("x64")
    } else if allowed.contains(Architecture::ARM64) {
        Some("arm64")
    } else {
        None
    };

    Some(InstallerAnalysis {
        technology: Some("inno".to_string()),
        architecture: architecture.map(str::to_string),
        scope: scope.map(str::to_string),
        scope_switches,
        ..Default::default()
    })
}

// ── NSIS ─────────────────────────────────────────────────

fn analyze_nsis(
    path: &Path,
    file: &mut File,
    overlay_offset: u64,
    level: Option<ExecutionLevel>,
) -> Option<InstallerAnalysis> {
    if !has_nsis_header(file, overlay_offset).unwrap_or(false) {
        return None;
    }

    let mut analysis = InstallerAnalysis {
        technology: Some("nullsoft".to_string()),
        scope: match level {
            Some(ExecutionLevel::Administrator) => Some(SCOPE_MACHINE.to_string()),
            Some(ExecutionLevel::Invoker) => Some(SCOPE_USER.to_string()),
            Some(ExecutionLevel::HighestAvailable) | None => None,
        },
        ..Default::default()
    };

    if file.metadata().ok()?.len() > MAX_NSIS_PARSE_SIZE {
        return Some(analysis);
    }
    let script = guarded(|| {
        let data = std::fs::read(path).ok()?;
        let installer = nsis::NsisInstaller::from_bytes(&data).ok()?;
        Some(read_nsis_script(&installer))
    });
    let Some(script) = script else {
        return Some(analysis);
    };

    if analysis.scope.is_none() {
        analysis.scope = script.scope.map(str::to_string);
    }
    // With both modes available and no clear default, an administrator gets the machine mode.
    if analysis.scope.is_none() && script.scope_switches.is_some() {
        analysis.scope = Some(SCOPE_MACHINE.to_string());
    }
    analysis.scope_switches = script.scope_switches;
    analysis.nsis_norestart = script.norestart;
    Some(analysis)
}

/// The NSIS data follows the program, on a 512-byte boundary, and starts with
/// `flags, 0xDEADBEEF, "NullsoftInst"`.
fn has_nsis_header(file: &mut File, overlay_offset: u64) -> io::Result<bool> {
    const SIGNATURE: &[u8] = b"\xEF\xBE\xAD\xDENullsoftInst";
    let start = overlay_offset - overlay_offset % 512;
    file.seek(SeekFrom::Start(start))?;
    let mut overlay = Vec::new();
    file.take(1024 * 1024).read_to_end(&mut overlay)?;
    Ok(overlay
        .chunks(512)
        .any(|block| block.get(4..4 + SIGNATURE.len()) == Some(SIGNATURE)))
}

#[derive(Default)]
struct NsisScript {
    scope: Option<&'static str>,
    scope_switches: Option<ScopeSwitches>,
    norestart: Option<String>,
}

fn read_nsis_script(installer: &nsis::NsisInstaller<'_>) -> NsisScript {
    let data = installer.header_data();
    let unicode = !matches!(installer.string_encoding(), nsis::strings::StringEncoding::Ansi);
    let find = |text: &str| find_whole_string(data, text, unicode);

    // MultiUser.nsh looks for "/AllUsers", electron-builder for "allusers" without the slash.
    let option = |name: &str| {
        find(&format!("/{name}"))
            .or_else(|| find(name).filter(|found| found == name).map(|found| format!("/{found}")))
    };
    let scope_switches = match (option("currentuser"), option("allusers")) {
        (Some(user), Some(machine)) => Some(ScopeSwitches { user, machine }),
        _ => None,
    };

    // Where the script registers its uninstaller, else where it installs by default.
    let uninstall_entry = installer.registry_ops().filter_map(Result::ok).find_map(|op| {
        let nsis::RegistryOp::Write(write) = op else { return None };
        let key = write.key().ok()?.to_string().to_ascii_lowercase();
        if !key.contains(r"currentversion\uninstall") {
            return None;
        }
        match write.root() as u32 {
            0x8000_0001 => Some(SCOPE_USER),
            0x8000_0002 => Some(SCOPE_MACHINE),
            _ => None,
        }
    });
    let scope = uninstall_entry.or_else(|| scope_of_folder(&installer.install_dir().ok()?.to_string()));

    NsisScript { scope, scope_switches, norestart: find("/norestart") }
}

/// Who can use a program installed in this NSIS folder.
fn scope_of_folder(folder: &str) -> Option<&'static str> {
    // NSIS 3 without Unicode writes special folders as 0x02 and two more bytes, which the
    // parser passes on as they are: 0x80 and up is Program Files, less is a CSIDL number.
    if let Some(code) = folder.strip_prefix('\u{2}') {
        return match code.chars().next()? as u32 {
            0x1A | 0x1C | 0x28 => Some(SCOPE_USER), // $APPDATA, $LOCALAPPDATA, $PROFILE
            0x80.. => Some(SCOPE_MACHINE),
            _ => None,
        };
    }
    let folder = folder.to_ascii_uppercase();
    if folder.contains("PROGRAMFILES") {
        Some(SCOPE_MACHINE)
    } else if folder.contains("APPDATA") || folder.contains("$PROFILE") {
        Some(SCOPE_USER)
    } else {
        None
    }
}

/// Finds `text` as a complete NUL-terminated string, ignoring ASCII case, and returns it as
/// written in `data`. Part of a longer string does not count: scripts often hold the command
/// line of another installer.
fn find_whole_string(data: &[u8], text: &str, unicode: bool) -> Option<String> {
    let width = if unicode { 2 } else { 1 };
    let total = (text.len() + 2) * width;
    data.windows(total).find_map(|window| {
        let mut found = String::with_capacity(text.len());
        for (index, unit) in window.chunks(width).enumerate() {
            if unit.get(1).is_some_and(|high| *high != 0) {
                return None;
            }
            let expected = if index == 0 { 0 } else { *text.as_bytes().get(index - 1).unwrap_or(&0) };
            if !unit[0].eq_ignore_ascii_case(&expected) {
                return None;
            }
            if expected != 0 {
                found.push(unit[0] as char);
            }
        }
        Some(found)
    })
}

// ── WiX Burn bundles ─────────────────────────────────────

fn analyze_burn(file: &mut File, section_offset: u64) -> InstallerAnalysis {
    let mut analysis = InstallerAnalysis {
        technology: Some("burn".to_string()),
        ..Default::default()
    };
    let Some(manifest) = guarded(|| read_burn_manifest(file, section_offset).ok()) else {
        return analysis;
    };

    let scope = xml_attribute(&manifest, "Registration", "PerMachine")
        .map(|value| if value.eq_ignore_ascii_case("yes") { SCOPE_MACHINE } else { SCOPE_USER })
        .or_else(|| {
            match xml_attribute(&manifest, "Registration", "Scope")?.to_ascii_lowercase().as_str() {
                "permachine" => Some(SCOPE_MACHINE),
                "peruser" => Some(SCOPE_USER),
                _ => None,
            }
        });
    analysis.scope = scope.map(str::to_string);
    if xml_attribute(&manifest, "BurnManifest", "Win64").is_some_and(|v| v.eq_ignore_ascii_case("yes")) {
        analysis.architecture = Some("x64".to_string());
    }
    analysis
}

/// The `.wixburn` section says where the first attached cabinet is. It holds the user
/// interface, and the manifest as its file "0".
fn read_burn_manifest(file: &mut File, section_offset: u64) -> io::Result<String> {
    const MAX_CABINET: u32 = 256 * 1024 * 1024;
    const MAX_MANIFEST: u64 = 32 * 1024 * 1024;

    file.seek(SeekFrom::Start(section_offset))?;
    let mut section = [0u8; 52];
    file.read_exact(&mut section)?;
    let field = |offset: usize| u32::from_le_bytes(section[offset..offset + 4].try_into().unwrap());
    if field(0) != 0x00F1_4300 {
        return Err(invalid("not a Burn section"));
    }
    let (stub_size, container_count, cabinet_size) = (field(24), field(44), field(48));
    if container_count == 0 || cabinet_size > MAX_CABINET {
        return Err(invalid("unexpected Burn container"));
    }

    file.seek(SeekFrom::Start(stub_size.into()))?;
    let mut cabinet = Vec::new();
    file.take(cabinet_size.into()).read_to_end(&mut cabinet)?;

    let mut cabinet = cab::Cabinet::new(io::Cursor::new(cabinet))?;
    let mut manifest = Vec::new();
    cabinet.read_file("0")?.take(MAX_MANIFEST).read_to_end(&mut manifest)?;
    Ok(String::from_utf8_lossy(&manifest).into_owned())
}

/// Value of an attribute of the first `element` in an XML text.
fn xml_attribute(xml: &str, element: &str, attribute: &str) -> Option<String> {
    let (_, tag) = xml.match_indices(element).find_map(|(start, name)| {
        let opened = xml[..start].ends_with(['<', ':']);
        let rest = &xml[start + name.len()..];
        (opened && rest.starts_with(|c: char| c.is_whitespace()))
            .then(|| (start, &rest[..rest.find('>').unwrap_or(rest.len())]))
    })?;
    tag.match_indices(attribute).find_map(|(start, name)| {
        if !tag[..start].ends_with(char::is_whitespace) {
            return None;
        }
        let value = tag[start + name.len()..].trim_start().strip_prefix('=')?.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        value[1..].split_once(quote).map(|(value, _)| value.to_string())
    })
}

// ── Portable Executable headers ──────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
enum ExecutionLevel {
    Invoker,
    HighestAvailable,
    Administrator,
}

struct PeSection {
    name: [u8; 8],
    virtual_address: u32,
    virtual_size: u32,
    raw_offset: u64,
    raw_size: u32,
}

struct PeFile {
    machine: u16,
    resources: u32,
    sections: Vec<PeSection>,
    /// Where the program ends and attached data starts.
    overlay_offset: u64,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn u16_at(data: &[u8], offset: usize) -> io::Result<u16> {
    data.get(offset..offset + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| invalid("truncated"))
}

fn u32_at(data: &[u8], offset: usize) -> io::Result<u32> {
    data.get(offset..offset + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| invalid("truncated"))
}

impl PeFile {
    fn read(file: &mut File) -> io::Result<Self> {
        let mut dos = [0u8; 64];
        file.seek(SeekFrom::Start(0))?;
        file.read_exact(&mut dos)?;
        file.seek(SeekFrom::Start(u32_at(&dos, 0x3C)?.into()))?;
        let mut header = Vec::new();
        file.take(64 * 1024).read_to_end(&mut header)?;
        if !header.starts_with(b"PE\0\0") {
            return Err(invalid("not a PE file"));
        }

        let machine = u16_at(&header, 4)?;
        let section_count = u16_at(&header, 6)?;
        let optional_size = u16_at(&header, 20)? as usize;
        const OPTIONAL: usize = 24;
        let directories = match u16_at(&header, OPTIONAL)? {
            0x10B => 96,
            0x20B => 112,
            _ => return Err(invalid("unknown PE format")),
        };
        // Entry 2 of the data directories is the resource directory.
        let resources = if directories + 24 <= optional_size {
            u32_at(&header, OPTIONAL + directories + 16)?
        } else {
            0
        };

        let mut sections = Vec::with_capacity(section_count.into());
        for index in 0..section_count as usize {
            let base = OPTIONAL + optional_size + index * 40;
            let name = header.get(base..base + 8).ok_or_else(|| invalid("truncated"))?;
            sections.push(PeSection {
                name: name.try_into().unwrap(),
                virtual_size: u32_at(&header, base + 8)?,
                virtual_address: u32_at(&header, base + 12)?,
                raw_size: u32_at(&header, base + 16)?,
                raw_offset: u32_at(&header, base + 20)?.into(),
            });
        }
        let overlay_offset = sections
            .iter()
            .filter(|s| s.raw_size > 0)
            .map(|s| s.raw_offset + u64::from(s.raw_size))
            .max()
            .unwrap_or(0);
        Ok(Self { machine, resources, sections, overlay_offset })
    }

    fn section(&self, name: &[u8; 8]) -> Option<&PeSection> {
        self.sections.iter().find(|s| &s.name == name)
    }

    fn read_rva(&self, file: &mut File, rva: u32, length: u32) -> io::Result<Vec<u8>> {
        let section = self
            .sections
            .iter()
            .find(|s| {
                let size = s.virtual_size.max(s.raw_size);
                rva >= s.virtual_address && rva - s.virtual_address < size
            })
            .ok_or_else(|| invalid("address outside the file"))?;
        let offset = rva - section.virtual_address;
        file.seek(SeekFrom::Start(section.raw_offset + u64::from(offset)))?;
        let mut data = Vec::new();
        file.take(length.min(section.raw_size.saturating_sub(offset)).into())
            .read_to_end(&mut data)?;
        Ok(data)
    }

    /// The rights the program asks for in its application manifest.
    fn execution_level(&self, file: &mut File) -> Option<ExecutionLevel> {
        let manifest = self.application_manifest(file).ok()?;
        match xml_attribute(&manifest, "requestedExecutionLevel", "level")?
            .to_ascii_lowercase()
            .as_str()
        {
            "asinvoker" => Some(ExecutionLevel::Invoker),
            "highestavailable" => Some(ExecutionLevel::HighestAvailable),
            "requireadministrator" => Some(ExecutionLevel::Administrator),
            _ => None,
        }
    }

    fn application_manifest(&self, file: &mut File) -> io::Result<String> {
        const RT_MANIFEST: u32 = 24;
        const SUBDIRECTORY: u32 = 0x8000_0000;
        if self.resources == 0 {
            return Err(invalid("no resources"));
        }

        // Resource tree: type, then name, then language. Any name and language will do.
        let mut offset = 0;
        for wanted in [Some(RT_MANIFEST), None, None] {
            let head = self.read_rva(file, self.resources.saturating_add(offset), 16)?;
            let count = u32::from(u16_at(&head, 12)?) + u32::from(u16_at(&head, 14)?);
            let table = self.resources.saturating_add(offset).saturating_add(16);
            let entries = self.read_rva(file, table, count * 8)?;
            let entry = entries
                .chunks_exact(8)
                .find(|entry| wanted.is_none() || u32_at(entry, 0).ok() == wanted)
                .ok_or_else(|| invalid("no manifest"))?;
            offset = u32_at(entry, 4)?;
            if wanted.is_some() && offset & SUBDIRECTORY == 0 {
                return Err(invalid("unexpected resource"));
            }
            offset &= !SUBDIRECTORY;
        }
        let data = self.read_rva(file, self.resources.saturating_add(offset), 16)?;
        let size = u32_at(&data, 4)?.min(1024 * 1024);
        let manifest = self.read_rva(file, u32_at(&data, 0)?, size)?;
        Ok(String::from_utf8_lossy(&manifest).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_attribute_reads_the_named_element_only() {
        let xml = r#"<a><Registrations PerMachine="no"/><x:Registration Id='1' NotPerMachine="no" PerMachine = "yes">"#;
        assert_eq!(xml_attribute(xml, "Registration", "PerMachine").as_deref(), Some("yes"));
        assert_eq!(xml_attribute(xml, "Registration", "Id").as_deref(), Some("1"));
        assert_eq!(xml_attribute(xml, "Registration", "Missing"), None);
        assert_eq!(xml_attribute("<Registration PerMachine=", "Registration", "PerMachine"), None);
    }

    #[test]
    fn whole_strings_are_found_in_both_encodings() {
        let ansi = b"\0redist.exe /quiet /norestart\0/AllUsers\0";
        assert_eq!(find_whole_string(ansi, "/allusers", false).as_deref(), Some("/AllUsers"));
        assert_eq!(find_whole_string(ansi, "/norestart", false), None);

        let wide: Vec<u8> = "x\0\0/NORESTART\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(find_whole_string(&wide, "/norestart", true).as_deref(), Some("/NORESTART"));
        assert_eq!(find_whole_string(&wide, "/norest", true), None);
    }

    #[test]
    fn unreadable_files_are_unknown() {
        let path = std::env::temp_dir().join(format!("unicreate-analysis-{}.exe", std::process::id()));
        for content in [&b""[..], b"MZ", b"MZ not a program at all", &[0xFF; 4096]] {
            std::fs::write(&path, content).unwrap();
            assert_eq!(analyze_file(&path), InstallerAnalysis::default());
        }
        std::fs::remove_file(&path).unwrap();
        assert_eq!(analyze_file(&path), InstallerAnalysis::default());
    }
}
