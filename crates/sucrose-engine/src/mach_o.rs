//! What Sucrose reads from a Mach-O file without loading or running it: the architectures in its header, which is the one
//! thing the service learns about an engine library (D-028, 06-CONTEXT D-05), and the names one slice exports, which
//! `cargo xtask fetch-engines` checks before it accepts a libVLC (D-047).

use std::{collections::BTreeSet, fs::File, io::Read, path::Path};

use sucrose_platform::Arch;

/// How much of a file is read.
const HEAD_LEN: usize = 4096;

/// The most slices a fat header may name here; a header that names more is not understood.
const MAX_SLICES: u32 = 32;

/// The magic of a 64-bit thin file, and of a fat one with 32-bit and with 64-bit offsets.
const THIN_64: u32 = 0xfeed_facf;
const FAT: u32 = 0xcafe_babe;
const FAT_64: u32 = 0xcafe_babf;

/// The length of `mach_header_64`, of the start of a fat header, and of its `fat_arch` and `fat_arch_64` entries.
const THIN_HEADER_LEN: usize = 32;
const FAT_HEADER_LEN: usize = 8;
const FAT_ENTRY_LEN: usize = 20;
const FAT_ENTRY_64_LEN: usize = 32;

const CPU_X86_64: u32 = 0x0100_0007;
const CPU_ARM64: u32 = 0x0100_000c;

/// The bits of a CPU subtype that name it; the top byte holds capability flags.
const SUBTYPE: u32 = 0x00ff_ffff;

/// The load command of the symbol table, and the length of one of its `nlist_64` entries.
const LC_SYMTAB: u32 = 2;
const SYMBOL_LEN: usize = 16;

/// The bits of a symbol's `n_type`: a debugger's entry, private to its image, seen by other images, and the kind.
const N_STAB: u8 = 0xe0;
const N_PEXT: u8 = 0x10;
const N_EXT: u8 = 0x01;
const N_TYPE: u8 = 0x0e;
const N_UNDF: u8 = 0;

/// The architectures the Mach-O header at the start of a file names, `head` being the file's first bytes; `None` when
/// they are no header this reads or one that is cut or damaged. A slice for another processor is left out, and so is an
/// arm64e slice: a library of another maker built only for arm64e cannot be loaded by an arm64 program.
pub fn code_in(head: &[u8]) -> Option<Vec<Arch>> {
    // The fat header is big-endian; a thin file has the byte order of its processor.
    match word(head, 0, u32::from_be_bytes)? {
        FAT => fat_code(head, FAT_ENTRY_LEN),
        FAT_64 => fat_code(head, FAT_ENTRY_64_LEN),
        THIN_64 => thin_code(head, u32::from_be_bytes),
        magic if magic == THIN_64.swap_bytes() => thin_code(head, u32::from_le_bytes),
        _ => None,
    }
}

/// Whether the file at `path` is a Mach-O file without code for `arch`. It is `false` for every file that is not
/// understood, including one that cannot be read, so such a file is judged when it is loaded. Ask with
/// [`Arch::current`]: the architecture of the running process is what counts, x86_64 under Rosetta.
pub fn lacks_code_for(path: &Path, arch: Arch) -> bool {
    let mut head = Vec::with_capacity(HEAD_LEN);
    let read = File::open(path).and_then(|file| file.take(HEAD_LEN as u64).read_to_end(&mut head));
    read.is_ok() && code_in(&head).is_some_and(|code| !code.contains(&arch))
}

/// Why the exports of a Mach-O image cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MachOError {
    /// The file or the slice is no 64-bit Mach-O.
    #[error("not a 64-bit Mach-O file, or a fat file of such files")]
    NotMachO,
    /// No slice is code for the architecture asked for.
    #[error("the file has no code for this processor")]
    NoSlice,
    /// An offset or length names something outside the file.
    #[error("the file is cut or damaged: {0} lies outside it")]
    Cut(&'static str),
    /// The slice names no symbol table.
    #[error("the file has no symbol table")]
    NoSymbolTable,
}

/// The names the slice for `arch` of `image`, a whole thin or fat 64-bit file, offers to other images, without the
/// underscore the C compiler puts before a name. They are read from the slice's symbol table: external and defined
/// there, and not private to the image.
///
/// # Errors
/// [`MachOError`]: no such slice, or a header, command, table or name that is cut or damaged.
pub fn exported_symbols(image: &[u8], arch: Arch) -> Result<BTreeSet<String>, MachOError> {
    let slice = slice_of(image, arch)?;
    let order = match word(slice, 0, u32::from_be_bytes) {
        Some(THIN_64) => u32::from_be_bytes,
        Some(magic) if magic == THIN_64.swap_bytes() => u32::from_le_bytes,
        _ => return Err(MachOError::NotMachO),
    };
    let header = |at: usize| word(slice, at, order).ok_or(MachOError::Cut("the header"));
    if arch_of(header(4)?, header(8)?) != Some(arch) {
        return Err(MachOError::NoSlice);
    }
    let count = header(16)?;
    let commands = part(slice, THIN_HEADER_LEN, header(20)? as usize, "the load commands")?;

    let mut at = 0_usize;
    let mut table = None;
    for _ in 0..count {
        let field = |offset: usize| {
            at.checked_add(offset)
                .and_then(|at| word(commands, at, order))
                .ok_or(MachOError::Cut("a load command"))
        };
        let (command, size) = (field(0)?, field(4)? as usize);
        if size < 8 {
            return Err(MachOError::Cut("a load command"));
        }
        let body = part(commands, at, size, "a load command")?;
        if command == LC_SYMTAB {
            let value = |offset: usize| {
                word(body, offset, order)
                    .map(|value| value as usize)
                    .ok_or(MachOError::Cut("the symbol table command"))
            };
            table = Some((value(8)?, value(12)?, value(16)?, value(20)?));
        }
        at += size;
    }
    let (symbols_at, symbols, strings_at, strings_len) = table.ok_or(MachOError::NoSymbolTable)?;
    let symbols_len = symbols
        .checked_mul(SYMBOL_LEN)
        .ok_or(MachOError::Cut("the symbol table"))?;
    let entries = part(slice, symbols_at, symbols_len, "the symbol table")?;
    let strings = part(slice, strings_at, strings_len, "the string table")?;

    let mut names = BTreeSet::new();
    for entry in entries.as_chunks::<SYMBOL_LEN>().0 {
        let kind = entry[4];
        if kind & (N_STAB | N_PEXT) != 0 || kind & N_EXT == 0 || kind & N_TYPE == N_UNDF {
            continue;
        }
        let start = word(entry, 0, order).ok_or(MachOError::Cut("a symbol name"))? as usize;
        let rest = strings.get(start..).ok_or(MachOError::Cut("a symbol name"))?;
        let end = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(MachOError::Cut("a symbol name"))?;
        let name = String::from_utf8_lossy(&rest[..end]);
        names.insert(name.strip_prefix('_').unwrap_or(&name).to_owned());
    }
    Ok(names)
}

/// The slice of `image` for `arch`: the one a fat header names, else the whole file.
fn slice_of(image: &[u8], arch: Arch) -> Result<&[u8], MachOError> {
    let wide = match word(image, 0, u32::from_be_bytes) {
        Some(FAT) => false,
        Some(FAT_64) => true,
        _ => return Ok(image),
    };
    let entry_len = if wide { FAT_ENTRY_64_LEN } else { FAT_ENTRY_LEN };
    let count = word(image, 4, u32::from_be_bytes).ok_or(MachOError::Cut("the fat header"))?;
    if !(1..=MAX_SLICES).contains(&count) {
        return Err(MachOError::NotMachO);
    }
    let table = part(image, FAT_HEADER_LEN, count as usize * entry_len, "the fat header")?;
    for entry in table.chunks_exact(entry_len) {
        let value = |at: usize| word(entry, at, u32::from_be_bytes).ok_or(MachOError::Cut("the fat header"));
        if arch_of(value(0)?, value(4)?) != Some(arch) {
            continue;
        }
        // Offset and size: one word each, or two in the form with 64-bit values.
        let long = |at: usize| Ok::<u64, MachOError>(u64::from(value(at)?) << 32 | u64::from(value(at + 4)?));
        let (offset, size) = if wide {
            (long(8)?, long(16)?)
        } else {
            (u64::from(value(8)?), u64::from(value(12)?))
        };
        let outside = MachOError::Cut("a slice");
        let offset = usize::try_from(offset).map_err(|_| outside)?;
        let size = usize::try_from(size).map_err(|_| outside)?;
        return part(image, offset, size, "a slice");
    }
    Err(MachOError::NoSlice)
}

/// The `len` bytes of `bytes` at `at`, or `what` lies outside them.
fn part<'a>(bytes: &'a [u8], at: usize, len: usize, what: &'static str) -> Result<&'a [u8], MachOError> {
    at.checked_add(len)
        .and_then(|end| bytes.get(at..end))
        .ok_or(MachOError::Cut(what))
}

/// The four bytes of `head` at `at`, read by `order`.
fn word(head: &[u8], at: usize, order: fn([u8; 4]) -> u32) -> Option<u32> {
    let bytes = head.get(at..)?.first_chunk::<4>()?;
    Some(order(*bytes))
}

/// The architecture of one slice, when it is one Sucrose runs as on a Mac.
fn arch_of(cpu: u32, subtype: u32) -> Option<Arch> {
    match cpu {
        CPU_X86_64 => Some(Arch::X64),
        CPU_ARM64 if subtype & SUBTYPE == 0 => Some(Arch::Arm64),
        _ => None,
    }
}

fn thin_code(head: &[u8], order: fn([u8; 4]) -> u32) -> Option<Vec<Arch>> {
    let header = head.get(..THIN_HEADER_LEN)?;
    let arch = arch_of(word(header, 4, order)?, word(header, 8, order)?);
    Some(arch.into_iter().collect())
}

fn fat_code(head: &[u8], entry_len: usize) -> Option<Vec<Arch>> {
    let count = word(head, 4, u32::from_be_bytes)?;
    if !(1..=MAX_SLICES).contains(&count) {
        return None;
    }
    let table_len = usize::try_from(count).ok()?.checked_mul(entry_len)?;
    let table = head.get(FAT_HEADER_LEN..FAT_HEADER_LEN.checked_add(table_len)?)?;
    Some(
        table
            .chunks_exact(entry_len)
            .filter_map(|entry| arch_of(word(entry, 0, u32::from_be_bytes)?, word(entry, 4, u32::from_be_bytes)?))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const X86_64: u32 = 0x0100_0007;
    const ARM64: u32 = 0x0100_000c;
    /// The subtype of a plain arm64 slice, and of an arm64e one with its capability bits.
    const ARM64_ALL: u32 = 0;
    const ARM64E: u32 = 0x8000_0002;
    const X86_64_ALL: u32 = 3;

    /// A scratch folder of this process, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-mach-o-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create the scratch folder");
            Self(path)
        }

        fn file(&self, name: &str, content: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, content).expect("write a scratch file");
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A 64-bit thin header (32 bytes) of a library, in the byte order given.
    fn thin(cpu: u32, subtype: u32, big_endian: bool) -> Vec<u8> {
        [0xfeed_facf_u32, cpu, subtype, 6, 0, 0, 0, 0]
            .into_iter()
            .flat_map(|word| {
                if big_endian {
                    word.to_be_bytes()
                } else {
                    word.to_le_bytes()
                }
            })
            .collect()
    }

    /// A fat header naming one slice per `(cpu, subtype)`, big-endian as the format is; `wide` for the form with 64-bit
    /// offsets.
    fn fat(slices: &[(u32, u32)], wide: bool) -> Vec<u8> {
        let magic: u32 = if wide { 0xcafe_babf } else { 0xcafe_babe };
        let count = u32::try_from(slices.len()).expect("a few slices");
        let mut head = [magic.to_be_bytes(), count.to_be_bytes()].concat();
        for (cpu, subtype) in slices {
            head.extend(cpu.to_be_bytes());
            head.extend(subtype.to_be_bytes());
            // Offset, size and alignment, which nothing here reads.
            head.resize(head.len() + if wide { 24 } else { 12 }, 0);
        }
        head
    }

    /// What a file with this content lacks: (code for x86_64, code for arm64).
    fn lacks(scratch: &Scratch, content: &[u8]) -> (bool, bool) {
        let file = scratch.file("library", content);
        (lacks_code_for(&file, Arch::X64), lacks_code_for(&file, Arch::Arm64))
    }

    #[test]
    fn a_thin_header_has_one_architecture() {
        let scratch = Scratch::new("thin");
        for big_endian in [false, true] {
            let arm = thin(ARM64, ARM64_ALL, big_endian);
            let intel = thin(X86_64, X86_64_ALL, big_endian);

            assert_eq!(code_in(&arm), Some(vec![Arch::Arm64]), "big endian: {big_endian}");
            assert_eq!(code_in(&intel), Some(vec![Arch::X64]), "big endian: {big_endian}");
            assert_eq!(lacks(&scratch, &arm), (true, false), "big endian: {big_endian}");
            assert_eq!(lacks(&scratch, &intel), (false, true), "big endian: {big_endian}");
        }
    }

    #[test]
    fn a_fat_header_has_every_slice() {
        let scratch = Scratch::new("fat");
        for wide in [false, true] {
            let universal = fat(&[(X86_64, X86_64_ALL), (ARM64, ARM64_ALL)], wide);
            assert_eq!(code_in(&universal), Some(vec![Arch::X64, Arch::Arm64]), "wide: {wide}");
            assert_eq!(lacks(&scratch, &universal), (false, false), "wide: {wide}");

            // An arm64e slice is no arm64 code for a library of another maker.
            let pointer_signed = fat(&[(X86_64, X86_64_ALL), (ARM64, ARM64E)], wide);
            assert_eq!(code_in(&pointer_signed), Some(vec![Arch::X64]), "wide: {wide}");
            assert_eq!(lacks(&scratch, &pointer_signed), (false, true), "wide: {wide}");
        }
        assert_eq!(lacks(&scratch, &thin(ARM64, ARM64E, false)), (true, true));
        // A header of 32 slices, the most that is read, and more file behind what is read.
        let mut many = fat(&[(ARM64, ARM64_ALL); 32], true);
        many.resize(3 * HEAD_LEN, 0);
        assert_eq!(lacks(&scratch, &many), (true, false));
    }

    #[test]
    fn a_file_that_is_no_mach_o_lacks_nothing() {
        let scratch = Scratch::new("other");
        let mut portable_executable = b"MZ\x90\x00".to_vec();
        portable_executable.resize(512, 0);
        // A 32-bit thin header is none this reads.
        let mut thirty_two_bit = thin(7, 3, false);
        thirty_two_bit[0] = 0xce;
        for content in [portable_executable, thirty_two_bit, b"x".to_vec(), Vec::new()] {
            assert_eq!(code_in(&content), None, "{:?}", content.get(..4));
            assert_eq!(lacks(&scratch, &content), (false, false), "{:?}", content.get(..4));
        }
        assert!(
            !lacks_code_for(&scratch.0.join("not there"), Arch::Arm64),
            "a missing file"
        );
        assert!(!lacks_code_for(&scratch.0, Arch::Arm64), "a folder");
    }

    /// A little-endian 64-bit library of `cpu`: the header, a command that is not the symbol table, the symbol table
    /// command, one `nlist_64` per `(name, n_type)` and the string table.
    fn library(cpu: u32, symbols: &[(&str, u8)]) -> Vec<u8> {
        let mut strings = vec![0_u8];
        let mut entries = Vec::new();
        for (name, kind) in symbols {
            entries.extend(u32::try_from(strings.len()).expect("small").to_le_bytes());
            entries.extend([*kind, 1, 0, 0]);
            entries.extend(0_u64.to_le_bytes());
            strings.extend(name.as_bytes());
            strings.push(0);
        }
        let symbols_at = 32 + 16 + 24;
        let strings_at = symbols_at + entries.len();
        let words = |values: &[usize]| -> Vec<u8> {
            values
                .iter()
                .flat_map(|&value| u32::try_from(value).expect("small").to_le_bytes())
                .collect()
        };
        let mut image = words(&[0xfeed_facf, cpu as usize, 0, 6, 2, 16 + 24, 0, 0]);
        image.extend(words(&[0x1d, 16, 0, 0]));
        image.extend(words(&[2, 24, symbols_at, symbols.len(), strings_at, strings.len()]));
        image.extend(entries);
        image.extend(strings);
        image
    }

    /// A fat file of these slices, in the form with 32-bit or with 64-bit offsets.
    fn fat_of(slices: &[(u32, Vec<u8>)], wide: bool) -> Vec<u8> {
        let magic: u32 = if wide { 0xcafe_babf } else { 0xcafe_babe };
        let mut head = [magic.to_be_bytes(), (slices.len() as u32).to_be_bytes()].concat();
        let mut at = 4096_usize;
        for (cpu, slice) in slices {
            head.extend(cpu.to_be_bytes());
            head.extend(0_u32.to_be_bytes());
            if wide {
                head.extend((at as u64).to_be_bytes());
                head.extend((slice.len() as u64).to_be_bytes());
                head.extend([0_u8; 8]);
            } else {
                head.extend((at as u32).to_be_bytes());
                head.extend((slice.len() as u32).to_be_bytes());
                head.extend([0_u8; 4]);
            }
            at += 4096;
        }
        for (index, (_, slice)) in slices.iter().enumerate() {
            head.resize(4096 * (index + 1), 0);
            head.extend(slice);
        }
        head
    }

    #[test]
    fn exported_symbols_of_a_slice_are_read_and_a_cut_table_is_an_error() {
        // N_SECT | N_EXT is an export; a local, a private external, an undefined one and a debugger entry are not.
        let symbols = [
            ("_var_Type", 0x0f),
            ("_libvlc_new", 0x03),
            ("_local", 0x0e),
            ("_private", 0x1f),
            ("_imported", 0x01),
            ("_stab", 0xe1),
        ];
        let expected: BTreeSet<String> = ["libvlc_new", "var_Type"].map(str::to_owned).into();
        let intel = library(X86_64, &symbols);
        let arm = library(ARM64, &[("_vlc_list_release", 0x0f), ("plain", 0x0f)]);
        let arm_names: BTreeSet<String> = ["plain", "vlc_list_release"].map(str::to_owned).into();

        assert_eq!(exported_symbols(&intel, Arch::X64), Ok(expected.clone()));
        assert_eq!(exported_symbols(&intel, Arch::Arm64), Err(MachOError::NoSlice));
        for wide in [false, true] {
            let universal = fat_of(&[(X86_64, intel.clone()), (ARM64, arm.clone())], wide);
            assert_eq!(
                exported_symbols(&universal, Arch::X64),
                Ok(expected.clone()),
                "wide: {wide}"
            );
            assert_eq!(
                exported_symbols(&universal, Arch::Arm64),
                Ok(arm_names.clone()),
                "wide: {wide}"
            );
            // The second slice ends outside the file.
            assert_eq!(
                exported_symbols(&universal[..universal.len() - 1], Arch::Arm64),
                Err(MachOError::Cut("a slice")),
                "wide: {wide}"
            );
            assert_eq!(
                exported_symbols(&universal[..20], Arch::X64),
                Err(MachOError::Cut("the fat header"))
            );
        }

        let at = |offset: usize, value: u32| {
            let mut image = intel.clone();
            image[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            exported_symbols(&image, Arch::X64)
        };
        // The fields of the symbol table command, which follows the header and a command of 16 bytes.
        assert_eq!(at(56, u32::MAX), Err(MachOError::Cut("the symbol table")));
        assert_eq!(at(60, u32::MAX), Err(MachOError::Cut("the symbol table")));
        assert_eq!(at(60, 1000), Err(MachOError::Cut("the symbol table")));
        assert_eq!(at(64, u32::MAX), Err(MachOError::Cut("the string table")));
        assert_eq!(at(68, 1), Err(MachOError::Cut("a symbol name")));
        assert_eq!(at(20, u32::MAX), Err(MachOError::Cut("the load commands")));
        assert_eq!(at(36, 4), Err(MachOError::Cut("a load command")));
        assert_eq!(at(36, u32::MAX), Err(MachOError::Cut("a load command")));
        assert_eq!(at(16, 3), Err(MachOError::Cut("a load command")));
        assert_eq!(at(48, 0x1d), Err(MachOError::NoSymbolTable));
        assert_eq!(
            exported_symbols(&intel[..intel.len() - 1], Arch::X64),
            Err(MachOError::Cut("the string table"))
        );
        assert_eq!(
            exported_symbols(&intel[..10], Arch::X64),
            Err(MachOError::Cut("the header"))
        );
        for other in [b"MZ\x90\x00".as_slice(), b"", &thin(ARM64, ARM64_ALL, false)[..3]] {
            assert_eq!(exported_symbols(other, Arch::Arm64), Err(MachOError::NotMachO));
        }
    }

    #[test]
    fn a_cut_or_oversized_fat_header_is_not_known() {
        let scratch = Scratch::new("cut");
        let universal = fat(&[(X86_64, X86_64_ALL), (ARM64, ARM64_ALL)], false);
        let count = |count: u32| {
            let mut head = fat(&[(ARM64, ARM64_ALL); 33], false);
            head[4..8].copy_from_slice(&count.to_be_bytes());
            head
        };
        // Java class files start like a fat header, with the version where the count is.
        let java_class = [0xca, 0xfe, 0xba, 0xbe, 0x00, 0x00, 0x00, 0x41].to_vec();
        for content in [
            universal[..universal.len() - 1].to_vec(),
            universal[..8].to_vec(),
            universal[..6].to_vec(),
            universal[..3].to_vec(),
            thin(ARM64, ARM64_ALL, false)[..31].to_vec(),
            count(0),
            count(33),
            count(u32::MAX),
            java_class,
        ] {
            assert_eq!(code_in(&content), None, "{} bytes", content.len());
            assert_eq!(lacks(&scratch, &content), (false, false), "{} bytes", content.len());
        }
    }
}
