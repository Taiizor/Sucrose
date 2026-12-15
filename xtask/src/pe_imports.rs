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
    let directory = |index: usize| -> Result<(u32, u32), String> {
        if index >= directory_count {
            return Ok((0, 0));
        }
        let at = directories + index * 8;
        Ok((u32_at(bytes, at)?, u32_at(bytes, at + 4)?))
    };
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
        });
    }

    let mut names = Vec::new();
    let (import_rva, _) = directory(1)?;
    if import_rva != 0 {
        let mut at = rva_to_offset(&sections, import_rva)?;
        for _ in 0..MAX_DESCRIPTORS {
            let descriptor = bytes_at(bytes, at, 20)?;
            if descriptor.iter().all(|byte| *byte == 0) {
                break;
            }
            let name_rva = u32_at(bytes, at + 12)?;
            names.push(name_at(bytes, rva_to_offset(&sections, name_rva)?)?);
            at += 20;
        }
    }
    let (delay_rva, _) = directory(13)?;
    if delay_rva != 0 {
        let mut at = rva_to_offset(&sections, delay_rva)?;
        for _ in 0..MAX_DESCRIPTORS {
            let descriptor = bytes_at(bytes, at, 32)?;
            if descriptor.iter().all(|byte| *byte == 0) {
                break;
            }
            // Attributes bit 0 says the address fields are RVAs (every linker since VC 7).
            if u32_at(bytes, at)? & 1 == 0 {
                return Err("a delay-load descriptor with virtual addresses is not supported".to_owned());
            }
            names.push(name_at(bytes, rva_to_offset(&sections, u32_at(bytes, at + 4)?)?)?);
            at += 32;
        }
    }
    Ok(names)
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

/// The task `check-imports <exe>...`: prints each executable's imported libraries and `ok`, or `not allowed: <name>` for each
/// library outside the allow-list, and fails.
pub fn run(args: &[String]) -> std::process::ExitCode {
    use std::process::ExitCode;
    if args.is_empty() {
        eprintln!("usage: cargo xtask check-imports <exe>...");
        return ExitCode::FAILURE;
    }
    if !cfg!(windows) {
        eprintln!("check-imports runs on Windows only: the KnownDLLs list is read from the registry");
        return ExitCode::FAILURE;
    }
    let known = match known_dlls() {
        Ok(known) => known,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut failed = false;
    for path in args {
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
        match check_against(&names, &known) {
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
mod tests {
    use super::*;

    fn put_u16(image: &mut [u8], at: usize, value: u16) {
        image[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn put_u32(image: &mut [u8], at: usize, value: u32) {
        image[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// A small image with one section (`.idata`, mapped at 0x1000, in the file at 0x400) that holds the import
    /// descriptors of `names` and their names.
    fn image(pe32_plus: bool, names: &[&str]) -> Vec<u8> {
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
    fn the_known_dlls_are_read_from_the_registry_listing() {
        let output = "\r\nHKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\KnownDLLs\r\n    DllDirectory    REG_EXPAND_SZ    %SystemRoot%\\system32\r\n    kernel32    REG_SZ    kernel32.dll\r\n    _wow64cpu    REG_SZ    wow64cpu.dll\r\n    Odd    REG_SZ    KERNELBASE.DLL\r\n";
        assert_eq!(
            parse_known_dlls(output),
            strings(&["kernel32.dll", "wow64cpu.dll", "kernelbase.dll"])
        );
    }
}
