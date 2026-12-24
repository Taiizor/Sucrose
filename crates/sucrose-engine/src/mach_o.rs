//! The architectures a Mach-O file holds, read from its header. It is the one thing the service learns about an engine
//! library without loading or running it (D-028, 06-CONTEXT D-05): magic, slice count and the CPU type and subtype of
//! each slice, and nothing else.

use std::{fs::File, io::Read, path::Path};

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
