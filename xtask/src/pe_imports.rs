//! The import table of a Windows executable and the allow-list check of the elevated helper (D-054).
//!
//! Windows looks for an imported library in the executable's own folder before System32, except for the libraries of the
//! KnownDLLs list, which it always takes from System32. The elevated helper `sucrose-elevate.exe` sits in the per-user
//! App folder, which every process of the user can write, so its import table may name only KnownDLLs, `ntdll.dll` and the
//! `api-ms-win-*` / `ext-ms-win-*` API sets (which the loader resolves through its own schema, never from a folder).
//!
//! The reader is std only and the module has no OS call but the `reg.exe` the caller of [`known_dlls`] runs, so it builds
//! and its tests run on every OS.

use std::process::Command;

/// The registry keys that list the KnownDLLs of a native and of a 32-bit process.
const KNOWN_DLLS_KEYS: [&str; 2] = [
    r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\KnownDLLs",
    r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\KnownDLLs32",
];

/// The most import descriptors read from one table: a table that does not end by then is not a table.
const MAX_DESCRIPTORS: usize = 4096;

fn bytes_at(bytes: &[u8], offset: usize, len: usize) -> Result<&[u8], String> {
    offset
        .checked_add(len)
        .and_then(|end| bytes.get(offset..end))
        .ok_or_else(|| format!("the file ends before offset {offset} (+{len})"))
}

fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let raw = bytes_at(bytes, offset, 2)?;
    Ok(u16::from_le_bytes([raw[0], raw[1]]))
}

fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let raw = bytes_at(bytes, offset, 4)?;
    Ok(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

/// One section of the image: where it is mapped and where its bytes are in the file.
struct Section {
    virtual_address: u32,
    span: u32,
    raw_offset: u32,
    raw_size: u32,
}

/// The parts of the headers every reader here needs: the sections and where the data directories are.
struct Headers {
    sections: Vec<Section>,
    /// The file offset of the first data directory.
    directories: usize,
    directory_count: usize,
    /// The file offset of the optional header.
    optional: usize,
}

impl Headers {
    /// The RVA and size of data directory `index`; `(0, 0)` when the image has fewer directories.
    fn directory(&self, bytes: &[u8], index: usize) -> Result<(u32, u32), String> {
        if index >= self.directory_count {
            return Ok((0, 0));
        }
        let at = self.directories + index * 8;
        Ok((u32_at(bytes, at)?, u32_at(bytes, at + 4)?))
    }
}

/// Reads the DOS, PE and section headers of a PE32 or PE32+ image.
fn headers(bytes: &[u8]) -> Result<Headers, String> {
    if bytes_at(bytes, 0, 2)? != b"MZ" {
        return Err("not a PE file: no MZ header".to_owned());
    }
    let pe = u32_at(bytes, 0x3C)? as usize;
    if bytes_at(bytes, pe, 4)? != b"PE\0\0" {
        return Err("not a PE file: no PE signature".to_owned());
    }
    let section_count = usize::from(u16_at(bytes, pe + 6)?);
    let optional_size = usize::from(u16_at(bytes, pe + 20)?);
    let optional = pe + 24;
    let directories = match u16_at(bytes, optional)? {
        0x10B => optional + 96,
        0x20B => optional + 112,
        magic => return Err(format!("not a PE32 or PE32+ image (optional header magic {magic:#x})")),
    };
    let directory_count = u32_at(bytes, directories - 4)? as usize;
    let table = optional + optional_size;
    let mut sections = Vec::with_capacity(section_count);
    for index in 0..section_count {
        let at = table + index * 40;
        let virtual_size = u32_at(bytes, at + 8)?;
        let raw_size = u32_at(bytes, at + 16)?;
        sections.push(Section {
            virtual_address: u32_at(bytes, at + 12)?,
            span: virtual_size.max(raw_size),
            raw_offset: u32_at(bytes, at + 20)?,
            raw_size,
        });
    }
    Ok(Headers {
        sections,
        directories,
        directory_count,
        optional,
    })
}

/// The file offset of the relative virtual address `rva`.
fn rva_to_offset(sections: &[Section], rva: u32) -> Result<usize, String> {
    sections
        .iter()
        .find(|section| rva >= section.virtual_address && rva - section.virtual_address < section.span)
        .map(|section| (rva - section.virtual_address) as usize + section.raw_offset as usize)
        .ok_or_else(|| format!("the address {rva:#x} is in no section"))
}

/// The NUL-terminated name at `offset`.
fn name_at(bytes: &[u8], offset: usize) -> Result<String, String> {
    let tail = bytes
        .get(offset..)
        .ok_or_else(|| format!("the name at {offset} is outside the file"))?;
    let end = tail
        .iter()
        .take(260)
        .position(|byte| *byte == 0)
        .ok_or_else(|| format!("the name at {offset} has no end"))?;
    Ok(String::from_utf8_lossy(&tail[..end]).into_owned())
}

/// The names of the libraries a PE32 or PE32+ image imports (the import table, then the delay-load table), in the order
/// of the tables.
///
/// # Errors
/// A file that is not a PE image, or one that ends inside a structure the reader follows.
pub fn imports(bytes: &[u8]) -> Result<Vec<String>, String> {
    let header = headers(bytes)?;
    let sections = &header.sections;
    let directory = |index: usize| header.directory(bytes, index);
    let mut names = Vec::new();
    let (import_rva, _) = directory(1)?;
    if import_rva != 0 {
        let mut at = rva_to_offset(sections, import_rva)?;
        for _ in 0..MAX_DESCRIPTORS {
            let descriptor = bytes_at(bytes, at, 20)?;
            if descriptor.iter().all(|byte| *byte == 0) {
                break;
            }
            let name_rva = u32_at(bytes, at + 12)?;
            names.push(name_at(bytes, rva_to_offset(sections, name_rva)?)?);
            at += 20;
        }
    }
    let (delay_rva, _) = directory(13)?;
    if delay_rva != 0 {
        let mut at = rva_to_offset(sections, delay_rva)?;
        for _ in 0..MAX_DESCRIPTORS {
            let descriptor = bytes_at(bytes, at, 32)?;
            if descriptor.iter().all(|byte| *byte == 0) {
                break;
            }
            // Attributes bit 0 says the address fields are RVAs (every linker since VC 7).
            if u32_at(bytes, at)? & 1 == 0 {
                return Err("a delay-load descriptor with virtual addresses is not supported".to_owned());
            }
            names.push(name_at(bytes, rva_to_offset(sections, u32_at(bytes, at + 4)?)?)?);
            at += 32;
        }
    }
    Ok(names)
}

/// The machine type of a COFF header for an x86 image.
pub const MACHINE_I386: u16 = 0x14C;
/// The machine type of an x64 image.
pub const MACHINE_AMD64: u16 = 0x8664;
/// The machine type of an ARM64 image.
pub const MACHINE_ARM64: u16 = 0xAA64;

/// The machine type field of the COFF header: which processor the image is built for.
///
/// # Errors
/// A file that is not a PE image, or one that ends inside its headers.
pub fn machine(bytes: &[u8]) -> Result<u16, String> {
    if bytes_at(bytes, 0, 2)? != b"MZ" {
        return Err("not a PE file: no MZ header".to_owned());
    }
    let pe = u32_at(bytes, 0x3C)? as usize;
    if bytes_at(bytes, pe, 4)? != b"PE\0\0" {
        return Err("not a PE file: no PE signature".to_owned());
    }
    u16_at(bytes, pe + 4)
}

/// The name of a machine type as Sucrose writes architectures: `x64`, `x86` or `ARM64`; the hex value for another one.
#[must_use]
pub fn machine_name(machine: u16) -> String {
    match machine {
        MACHINE_AMD64 => "x64".to_owned(),
        MACHINE_I386 => "x86".to_owned(),
        MACHINE_ARM64 => "ARM64".to_owned(),
        other => format!("machine {other:#x}"),
    }
}

/// The bytes of the section that holds the resource directory (where the version information of an image lives), `None`
/// for an image without resources.
///
/// # Errors
/// A file that is not a PE image, or one whose resource directory is in no section or ends outside the file.
pub fn resource_bytes(bytes: &[u8]) -> Result<Option<&[u8]>, String> {
    let header = headers(bytes)?;
    let (rva, _) = header.directory(bytes, 2)?;
    if rva == 0 {
        return Ok(None);
    }
    let section = header
        .sections
        .iter()
        .find(|section| rva >= section.virtual_address && rva - section.virtual_address < section.span)
        .ok_or_else(|| format!("the resource directory {rva:#x} is in no section"))?;
    bytes_at(bytes, section.raw_offset as usize, section.raw_size as usize).map(Some)
}

/// `image` without its Authenticode signature: the certificate table cut off and its data directory and the checksum zeroed.
/// An image without a certificate table is returned unchanged. A signing tool adds its table at the end of the file, so
/// this gives back the image a payload can be appended to (the installer is signed after its payload is written).
///
/// # Errors
/// A file that is not a PE image, or a certificate table that does not end the file.
pub fn strip_signature(image: &[u8]) -> Result<Vec<u8>, String> {
    let header = headers(image)?;
    let entry = header.directories + 4 * 8;
    if header.directory_count <= 4 {
        return Ok(image.to_vec());
    }
    let (offset, size) = (u32_at(image, entry)? as usize, u32_at(image, entry + 4)? as usize);
    if offset == 0 || size == 0 {
        return Ok(image.to_vec());
    }
    if offset.checked_add(size) != Some(image.len()) {
        return Err("the certificate table does not end the file".to_owned());
    }
    let mut stripped = image[..offset].to_vec();
    stripped[entry..entry + 8].fill(0);
    // The checksum field: zero means "not computed", which every user-mode loader accepts.
    stripped[header.optional + 64..header.optional + 68].fill(0);
    Ok(stripped)
}

/// Whether `name` is a library of the Visual C++ runtime (`VCRUNTIME140*.dll`, `MSVCP140*.dll`) that a PC without the
/// redistributable does not have.
fn is_vc_runtime(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".dll") && (name.starts_with("vcruntime140") || name.starts_with("msvcp140"))
}

/// Checks that no import is a Visual C++ runtime library (the setup is built with the static runtime so that the installer and
/// the uninstaller start on a PC without it).
///
/// # Errors
/// The imports that are runtime libraries, as written in the image.
pub fn check_no_vc_runtime(imports: &[String]) -> Result<(), Vec<String>> {
    let refused: Vec<String> = imports.iter().filter(|name| is_vc_runtime(name)).cloned().collect();
    if refused.is_empty() { Ok(()) } else { Err(refused) }
}

/// The libraries of this machine's KnownDLLs list (lower case), read with `reg.exe query` from the 64-bit and the 32-bit key.
///
/// # Errors
/// `reg.exe` cannot be run or the native key cannot be read (Windows only).
pub fn known_dlls() -> Result<Vec<String>, String> {
    let mut libraries = Vec::new();
    for (index, key) in KNOWN_DLLS_KEYS.iter().enumerate() {
        let output = Command::new("reg.exe")
            .args(["query", key])
            .output()
            .map_err(|error| format!("cannot run reg.exe: {error}"))?;
        if !output.status.success() {
            // The 32-bit key is optional.
            if index == 0 {
                return Err(format!("reg.exe query {key} failed"));
            }
            continue;
        }
        libraries.extend(parse_known_dlls(&String::from_utf8_lossy(&output.stdout)));
    }
    if libraries.is_empty() {
        return Err("the KnownDLLs list is empty".to_owned());
    }
    Ok(libraries)
}

/// The library names in the output of `reg.exe query` on a KnownDLLs key: the data of its `REG_SZ` values that end in `.dll`.
fn parse_known_dlls(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            line.split_once("REG_SZ")
                .map(|(_, data)| data.trim().to_ascii_lowercase())
        })
        .filter(|data| data.ends_with(".dll"))
        .collect()
}

/// Whether the loader never takes `name` from the executable's folder: a KnownDLL, `ntdll.dll` or an API set.
fn is_allowed(name: &str, known: &[String]) -> bool {
    let name = name.to_ascii_lowercase();
    name == "ntdll.dll" || name.starts_with("api-ms-win-") || name.starts_with("ext-ms-win-") || known.contains(&name)
}

/// Checks every import against the allow-list.
///
/// # Errors
/// The imported libraries that are none of KnownDLLs, `ntdll.dll` and the API sets, as written in the image.
pub fn check_against(imports: &[String], known: &[String]) -> Result<(), Vec<String>> {
    let refused: Vec<String> = imports
        .iter()
        .filter(|name| !is_allowed(name, known))
        .cloned()
        .collect();
    if refused.is_empty() { Ok(()) } else { Err(refused) }
}

/// The task `check-imports [--no-vc-runtime] <exe>...`: prints each executable's imported libraries and `ok`, or
/// `not allowed: <name>` for each library outside the allow-list, and fails. With `--no-vc-runtime` the only rule is that no
/// library of the Visual C++ runtime is imported (the setup, 05-92), which needs no registry and runs on every OS.
pub fn run(args: &[String]) -> std::process::ExitCode {
    use std::process::ExitCode;
    let no_vc_runtime = args.iter().any(|arg| arg == "--no-vc-runtime");
    let args: Vec<String> = args.iter().filter(|arg| *arg != "--no-vc-runtime").cloned().collect();
    if args.is_empty() {
        eprintln!("usage: cargo xtask check-imports [--no-vc-runtime] <exe>...");
        return ExitCode::FAILURE;
    }
    if !no_vc_runtime && !cfg!(windows) {
        eprintln!("check-imports runs on Windows only: the KnownDLLs list is read from the registry");
        return ExitCode::FAILURE;
    }
    let known = if no_vc_runtime {
        Vec::new()
    } else {
        match known_dlls() {
            Ok(known) => known,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        }
    };
    let mut failed = false;
    for path in &args {
        println!("{path}");
        let names = match std::fs::read(path)
            .map_err(|error| format!("cannot read {path}: {error}"))
            .and_then(|bytes| imports(&bytes).map_err(|error| format!("{path}: {error}")))
        {
            Ok(names) => names,
            Err(error) => {
                eprintln!("{error}");
                failed = true;
                continue;
            }
        };
        for name in &names {
            println!("  {name}");
        }
        let verdict = if no_vc_runtime {
            check_no_vc_runtime(&names)
        } else {
            check_against(&names, &known)
        };
        match verdict {
            Ok(()) => println!("ok"),
            Err(refused) => {
                for name in refused {
                    println!("not allowed: {name}");
                }
                failed = true;
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn put_u16(image: &mut [u8], at: usize, value: u16) {
        image[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u32(image: &mut [u8], at: usize, value: u32) {
        image[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// A small image with one section (`.idata`, mapped at 0x1000, in the file at 0x400) that holds the import
    /// descriptors of `names` and their names.
    pub(crate) fn image(pe32_plus: bool, names: &[&str]) -> Vec<u8> {
        let (magic, directory_offset, optional_size) = if pe32_plus { (0x20B, 112, 240) } else { (0x10B, 96, 224) };
        let mut image = vec![0_u8; 0x400];
        image[0..2].copy_from_slice(b"MZ");
        put_u32(&mut image, 0x3C, 0x40);
        image[0x40..0x44].copy_from_slice(b"PE\0\0");
        put_u16(&mut image, 0x46, 1); // one section
        put_u16(&mut image, 0x54, optional_size);
        let optional = 0x58;
        put_u16(&mut image, optional, magic);
        put_u32(&mut image, optional + directory_offset - 4, 16);
        let table = optional + usize::from(optional_size);
        let descriptors = (names.len() + 1) * 20;
        let mut data = vec![0_u8; descriptors];
        for (index, name) in names.iter().enumerate() {
            let name_rva = 0x1000 + u32::try_from(data.len()).expect("small");
            data.extend_from_slice(name.as_bytes());
            data.push(0);
            data[index * 20 + 12..index * 20 + 16].copy_from_slice(&name_rva.to_le_bytes());
        }
        put_u32(&mut image, optional + directory_offset + 8, 0x1000);
        put_u32(
            &mut image,
            optional + directory_offset + 12,
            u32::try_from(descriptors).expect("small"),
        );
        image[table..table + 6].copy_from_slice(b".idata");
        put_u32(&mut image, table + 8, u32::try_from(data.len()).expect("small"));
        put_u32(&mut image, table + 12, 0x1000);
        put_u32(&mut image, table + 16, u32::try_from(data.len()).expect("small"));
        put_u32(&mut image, table + 20, 0x400);
        image.extend_from_slice(&data);
        image
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_imports_of_a_pe32_plus_image_are_read() {
        let bytes = image(true, &["KERNEL32.dll", "ntdll.dll"]);
        assert_eq!(imports(&bytes), Ok(strings(&["KERNEL32.dll", "ntdll.dll"])));
    }

    #[test]
    fn the_imports_of_a_pe32_image_are_read() {
        let bytes = image(false, &["KERNEL32.dll", "VCRUNTIME140.dll"]);
        assert_eq!(imports(&bytes), Ok(strings(&["KERNEL32.dll", "VCRUNTIME140.dll"])));
    }

    #[test]
    fn a_library_outside_known_dlls_is_named() {
        let known = strings(&["kernel32.dll", "advapi32.dll"]);
        assert_eq!(
            check_against(&strings(&["dwmapi.dll"]), &known),
            Err(strings(&["dwmapi.dll"]))
        );
        assert_eq!(
            check_against(
                &strings(&[
                    "KERNEL32.dll",
                    "ntdll.dll",
                    "api-ms-win-crt-runtime-l1-1-0.dll",
                    "ext-ms-win-foo.dll"
                ]),
                &known
            ),
            Ok(())
        );
        assert_eq!(
            check_against(&strings(&["kernel32.dll", "VCRUNTIME140.dll", "dwmapi.dll"]), &known),
            Err(strings(&["VCRUNTIME140.dll", "dwmapi.dll"]))
        );
    }

    #[test]
    fn a_truncated_or_non_pe_file_is_an_error() {
        assert!(imports(b"").is_err());
        assert!(imports(b"hello world, this is not a program").is_err());
        let bytes = image(true, &["KERNEL32.dll"]);
        assert!(
            imports(&bytes[..bytes.len() - 20]).is_err(),
            "the table ends inside the file"
        );
        assert!(imports(&bytes[..0x50]).is_err(), "the headers end inside the file");
    }

    #[test]
    fn the_machine_type_is_read() {
        let mut bytes = image(true, &["KERNEL32.dll"]);
        put_u16(&mut bytes, 0x44, MACHINE_AMD64);
        assert_eq!(machine(&bytes), Ok(MACHINE_AMD64));
        assert_eq!(machine_name(MACHINE_AMD64), "x64");
        put_u16(&mut bytes, 0x44, MACHINE_I386);
        assert_eq!(machine(&bytes).map(machine_name), Ok("x86".to_owned()));
        put_u16(&mut bytes, 0x44, MACHINE_ARM64);
        assert_eq!(machine(&bytes).map(machine_name), Ok("ARM64".to_owned()));
        put_u16(&mut bytes, 0x44, 0x1c0);
        assert_eq!(machine(&bytes).map(machine_name), Ok("machine 0x1c0".to_owned()));
        assert!(machine(b"not a program at all, just text, longer than the header").is_err());
        assert!(machine(&bytes[..0x40]).is_err(), "the PE signature is outside the file");
    }

    #[test]
    fn no_vc_runtime_refuses_vcruntime_and_msvcp() {
        assert_eq!(
            check_no_vc_runtime(&strings(&["KERNEL32.dll", "ntdll.dll", "dwmapi.dll"])),
            Ok(())
        );
        assert_eq!(
            check_no_vc_runtime(&strings(&[
                "KERNEL32.dll",
                "VCRUNTIME140.dll",
                "vcruntime140_1.DLL",
                "MSVCP140.dll",
                "msvcp140_2.dll",
                "api-ms-win-crt-runtime-l1-1-0.dll",
            ])),
            Err(strings(&[
                "VCRUNTIME140.dll",
                "vcruntime140_1.DLL",
                "MSVCP140.dll",
                "msvcp140_2.dll"
            ]))
        );
        // Only the runtime of Visual C++ 14: another library that merely starts alike is not one.
        assert_eq!(check_no_vc_runtime(&strings(&["vcruntime.dll", "msvcrt.dll"])), Ok(()));
        // The same check reads the names out of a real image.
        let bytes = image(false, &["KERNEL32.dll", "VCRUNTIME140.dll"]);
        let names = imports(&bytes).expect("imports");
        assert_eq!(check_no_vc_runtime(&names), Err(strings(&["VCRUNTIME140.dll"])));
    }

    #[test]
    fn the_signature_of_an_image_is_cut_off_and_an_unsigned_one_is_left_alone() {
        let unsigned = image(true, &["KERNEL32.dll"]);
        assert_eq!(strip_signature(&unsigned), Ok(unsigned.clone()));
        let certificate_entry = 0x58 + 112 + 4 * 8;
        let mut signed = unsigned.clone();
        put_u32(&mut signed, 0x58 + 64, 0xDEAD_BEEF);
        put_u32(
            &mut signed,
            certificate_entry,
            u32::try_from(unsigned.len()).expect("small"),
        );
        put_u32(&mut signed, certificate_entry + 4, 16);
        signed.extend_from_slice(&[0xAB; 16]);
        let stripped = strip_signature(&signed).expect("strip");
        assert_eq!(stripped.len(), unsigned.len());
        assert_eq!(
            stripped, unsigned,
            "the checksum and the certificate entry are zero again"
        );
        // A table that does not end the file is not one this cuts blindly.
        put_u32(&mut signed, certificate_entry + 4, 8);
        assert!(strip_signature(&signed).is_err());
        assert!(strip_signature(b"MZ").is_err());
    }

    #[test]
    fn the_section_with_the_resources_is_found() {
        let mut bytes = image(true, &["KERNEL32.dll"]);
        assert_eq!(resource_bytes(&bytes), Ok(None));
        put_u32(&mut bytes, 0x58 + 112 + 2 * 8, 0x1000);
        put_u32(&mut bytes, 0x58 + 112 + 2 * 8 + 4, 16);
        let section = resource_bytes(&bytes).expect("section").expect("resources");
        assert_eq!(section, &bytes[0x400..]);
        put_u32(&mut bytes, 0x58 + 112 + 2 * 8, 0x9000);
        assert!(resource_bytes(&bytes).is_err(), "an address in no section");
    }

    #[test]
    fn the_known_dlls_are_read_from_the_registry_listing() {
        let output = "\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\KnownDLLs\r\n    DllDirectory    REG_EXPAND_SZ    %SystemRoot%\\system32\r\n    kernel32    REG_SZ    kernel32.dll\r\n    _wow64cpu    REG_SZ    wow64cpu.dll\r\n    Odd    REG_SZ    KERNELBASE.DLL\r\n";
        assert_eq!(
            parse_known_dlls(output),
            strings(&["kernel32.dll", "wow64cpu.dll", "kernelbase.dll"])
        );
    }
}
