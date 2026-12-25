//! What a video file is, read from its bytes and never from its name: the files the built-in player of macOS cannot
//! play (06-CONTEXT D-57 (2): such a file plays with mpv for that run). A theme's file is not trusted (T-06-88), so
//! the walk is bounded: at most [`BOXES`] boxes in one box, the fixed path of boxes to a track's codec, at most
//! [`READ_LIMIT`] bytes read in all and every size checked against the file.

use std::io::{self, Read, Seek, SeekFrom};

/// Why the built-in player of macOS cannot play a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// A Matroska or WebM file.
    Matroska,
    /// An MP4 or MOV whose video track has this codec, which the Mac has no decoder for in AVFoundation.
    Codec(String),
}

/// How many boxes of one box are looked at.
pub const BOXES: usize = 64;
/// How many bytes of a file are read at most.
pub const READ_LIMIT: u64 = 1 << 20;
/// How much of a file an EBML header is looked for in.
const EBML_BYTES: usize = 64;
/// The first bytes of an EBML document.
const EBML: [u8; 4] = [0x1A, 0x45, 0xDF, 0xA3];
/// The EBML element that names the kind of document.
const DOC_TYPE: u64 = 0x4282;
/// The boxes an ISO media or QuickTime file can start with.
const FIRST_BOXES: [&[u8; 4]; 7] = [b"ftyp", b"moov", b"mdat", b"free", b"wide", b"skip", b"pnot"];

/// Why the built-in player cannot play `file`, or `None` when only the player can tell. `av1` says whether the Mac
/// decodes AV1 ([`av1_decoder`]). Anything that is not understood, a cut or damaged file included, is `None`.
///
/// # Errors
/// When the file cannot be read.
pub fn refusal<R: Read + Seek>(file: &mut R, av1: bool) -> io::Result<Option<Refusal>> {
    let length = file.seek(SeekFrom::End(0))?;
    let mut file = Bounded { file, length, read: 0 };
    let mut head = [0; EBML_BYTES];
    let count = file.take(0, &mut head)?;
    let head = &head[..count];
    if head.starts_with(&EBML) {
        return Ok(is_matroska(head).then_some(Refusal::Matroska));
    }
    let is_iso = head
        .get(4..8)
        .is_some_and(|name| FIRST_BOXES.iter().any(|first| first.as_slice() == name));
    if !is_iso {
        return Ok(None);
    }
    let codec = file.video_codec(Span { start: 0, end: length })?;
    Ok(codec.and_then(|codec| {
        let refused = match &codec {
            b"vp08" | b"vp09" => true,
            b"av01" => !av1,
            _ => false,
        };
        refused.then(|| Refusal::Codec(String::from_utf8_lossy(&codec).into_owned()))
    }))
}

/// Whether this Mac decodes AV1 in hardware, which is what AVFoundation plays it with; `false` on another OS and when
/// VideoToolbox cannot be asked.
#[must_use]
pub fn av1_decoder() -> bool {
    #[cfg(target_os = "macos")]
    {
        /// `kCMVideoCodecType_AV1`.
        const AV1: u32 = u32::from_be_bytes(*b"av01");
        // SAFETY: a system framework of macOS; loading it runs no code of this program's choosing.
        let Ok(library) =
            (unsafe { libloading::Library::new("/System/Library/Frameworks/VideoToolbox.framework/VideoToolbox") })
        else {
            return false;
        };
        // SAFETY: `Boolean VTIsHardwareDecodeSupported(CMVideoCodecType)`, available since macOS 10.13; the library stays
        // loaded while the symbol is called.
        unsafe {
            library
                .get::<unsafe extern "C" fn(u32) -> u8>(b"VTIsHardwareDecodeSupported\0")
                .is_ok_and(|supported| supported(AV1) != 0)
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// A number of EBML's variable length and how many bytes it takes: the leading zeros of its first byte say how many.
/// `marker` keeps the bit that ends them, as an element's ID does; a size does not.
fn ebml_number(bytes: &[u8], marker: bool) -> Option<(u64, usize)> {
    let first = *bytes.first()?;
    let length = first.leading_zeros() as usize + 1;
    if length > 8 {
        return None;
    }
    let bytes = bytes.get(..length)?;
    let top = if marker { first } else { first & !(0x80 >> (length - 1)) };
    let value = bytes[1..]
        .iter()
        .fold(u64::from(top), |value, byte| (value << 8) | u64::from(*byte));
    Some((value, length))
}

/// Whether the EBML header at the start of `head` names a Matroska or WebM document.
fn is_matroska(head: &[u8]) -> bool {
    let header = || {
        let rest = head.get(EBML.len()..)?;
        let (size, length) = ebml_number(rest, false)?;
        let body = rest.get(length..)?;
        // A header that goes on behind the bytes read is looked at as far as they go.
        Some(&body[..body.len().min(usize::try_from(size).unwrap_or(usize::MAX))])
    };
    let Some(mut elements) = header() else {
        return false;
    };
    // Every turn takes at least the two bytes of an ID and a size.
    while let Some((id, id_length)) = ebml_number(elements, true) {
        let Some((size, size_length)) = ebml_number(&elements[id_length..], false) else {
            break;
        };
        let start = id_length + size_length;
        let end = usize::try_from(size).ok().and_then(|size| start.checked_add(size));
        let Some(data) = end.and_then(|end| elements.get(start..end)) else {
            break;
        };
        if id == DOC_TYPE {
            let name = data.split(|byte| *byte == 0).next().unwrap_or_default();
            return name == b"webm" || name == b"matroska";
        }
        elements = &elements[start + data.len()..];
    }
    false
}

/// A part of the file: from the first byte of a box's body to the byte behind its last one.
#[derive(Clone, Copy)]
struct Span {
    start: u64,
    end: u64,
}

/// One box of an ISO media file.
#[derive(Clone, Copy)]
struct Atom {
    name: [u8; 4],
    body: Span,
}

/// The body of the first box of that name.
fn named(boxes: &[Atom], name: &[u8; 4]) -> Option<Span> {
    boxes.iter().find(|atom| &atom.name == name).map(|atom| atom.body)
}

/// A file that gives no more than [`READ_LIMIT`] bytes and nothing from behind its end.
struct Bounded<'a, R> {
    file: &'a mut R,
    length: u64,
    read: u64,
}

impl<R: Read + Seek> Bounded<'_, R> {
    /// Fills as much of `buffer` from `at` as the file and the limit give, and says how much.
    fn take(&mut self, at: u64, buffer: &mut [u8]) -> io::Result<usize> {
        let available = self.length.saturating_sub(at).min(READ_LIMIT - self.read);
        let wanted = buffer.len().min(usize::try_from(available).unwrap_or(usize::MAX));
        if wanted == 0 {
            return Ok(0);
        }
        self.file.seek(SeekFrom::Start(at))?;
        let mut count = 0;
        while count < wanted {
            match self.file.read(&mut buffer[count..wanted]) {
                Ok(0) => break,
                Ok(more) => count += more,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        self.read += count as u64;
        Ok(count)
    }

    /// The first `N` bytes of `span`, or `None` when it has fewer.
    fn bytes<const N: usize>(&mut self, span: Span) -> io::Result<Option<[u8; N]>> {
        if span.end.saturating_sub(span.start) < N as u64 {
            return Ok(None);
        }
        let mut buffer = [0; N];
        Ok((self.take(span.start, &mut buffer)? == N).then_some(buffer))
    }

    /// The boxes inside `within`, at most [`BOXES`] of them, up to the first one whose size cannot be right.
    fn boxes(&mut self, within: Span) -> io::Result<Vec<Atom>> {
        let mut boxes = Vec::new();
        let mut at = within.start;
        while boxes.len() < BOXES {
            let rest = Span {
                start: at,
                end: within.end,
            };
            let Some(header) = self.bytes::<8>(rest)? else {
                break;
            };
            let [a, b, c, d, name @ ..] = header;
            let remaining = within.end - at;
            let (size, head) = match u32::from_be_bytes([a, b, c, d]) {
                // To the end of what holds it.
                0 => (remaining, 8),
                // The size is the 64 bit number behind the name.
                1 => {
                    let Some(large) = self.bytes::<8>(Span {
                        start: at + 8,
                        end: within.end,
                    })?
                    else {
                        break;
                    };
                    (u64::from_be_bytes(large), 16)
                }
                size => (u64::from(size), 8),
            };
            if size < head || size > remaining {
                break;
            }
            boxes.push(Atom {
                name,
                body: Span {
                    start: at + head,
                    end: at + size,
                },
            });
            at += size;
        }
        Ok(boxes)
    }

    /// The body of the box `path` leads to from `boxes`, one name a level.
    fn follow(&mut self, boxes: &[Atom], path: &[&[u8; 4]]) -> io::Result<Option<Span>> {
        let Some((last, above)) = path.split_last() else {
            return Ok(None);
        };
        let mut boxes = boxes.to_vec();
        for name in above {
            let Some(body) = named(&boxes, name) else {
                return Ok(None);
            };
            boxes = self.boxes(body)?;
        }
        Ok(named(&boxes, last))
    }

    /// The codec of the video track the player takes: the first one that is switched on, else the first one. The path
    /// to it is fixed (`moov`, `trak`, `mdia`, `minf`, `stbl`, `stsd`), so boxes nested otherwise lead nowhere.
    fn video_codec(&mut self, file: Span) -> io::Result<Option<[u8; 4]>> {
        let top = self.boxes(file)?;
        let Some(movie) = named(&top, b"moov") else {
            return Ok(None);
        };
        let mut switched_off = None;
        for track in self.boxes(movie)? {
            if &track.name != b"trak" {
                continue;
            }
            let parts = self.boxes(track.body)?;
            let Some(media) = named(&parts, b"mdia") else {
                continue;
            };
            let media = self.boxes(media)?;
            let handler = match named(&media, b"hdlr") {
                Some(handler) => self.bytes::<12>(handler)?,
                None => None,
            };
            if handler.is_none_or(|handler| &handler[8..] != b"vide") {
                continue;
            }
            let Some(description) = self.follow(&media, &[b"minf", b"stbl", b"stsd"])? else {
                continue;
            };
            // Version and flags, the number of entries, then the first entry's size and name.
            let Some(entry) = self.bytes::<16>(description)? else {
                continue;
            };
            let codec = [entry[12], entry[13], entry[14], entry[15]];
            let flags = match named(&parts, b"tkhd") {
                Some(header) => self.bytes::<4>(header)?,
                None => None,
            };
            if flags.is_none_or(|flags| flags[3] & 1 == 1) {
                return Ok(Some(codec));
            }
            switched_off.get_or_insert(codec);
        }
        Ok(switched_off)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{self, File},
        io::Cursor,
        path::PathBuf,
    };

    use super::*;

    /// A folder of this process and test, removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-avf-{name}-{}", std::process::id()));
            fs::create_dir_all(&dir).expect("the temporary folder can be written");
            Self(dir)
        }

        /// What is read from a file of this folder holding `bytes`.
        fn read(&self, name: &str, bytes: &[u8], av1: bool) -> Option<Refusal> {
            let path = self.0.join(name);
            fs::write(&path, bytes).expect("write the file");
            refusal(&mut File::open(&path).expect("open the file"), av1).expect("the file is read")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn read(bytes: &[u8]) -> Option<Refusal> {
        refusal(&mut Cursor::new(bytes), false).expect("bytes in memory are read")
    }

    /// An ISO box: its size, its name and its body.
    fn boxed(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let size = u32::try_from(body.len() + 8).expect("a small box");
        [&size.to_be_bytes()[..], name, body].concat()
    }

    /// A track of the media type `handler` whose one sample entry is `codec`.
    fn trak(handler: &[u8; 4], codec: &[u8; 4], enabled: bool) -> Vec<u8> {
        let tkhd = boxed(b"tkhd", &[[0, 0, 0, u8::from(enabled)], [0; 4], [0; 4]].concat());
        let hdlr = boxed(b"hdlr", &[&[0; 8][..], handler, &[0; 13]].concat());
        let entry = boxed(codec, &[0; 78]);
        let stsd = boxed(b"stsd", &[&[0, 0, 0, 0][..], &1u32.to_be_bytes(), &entry].concat());
        let minf = boxed(b"minf", &boxed(b"stbl", &stsd));
        let mdia = boxed(b"mdia", &[hdlr, minf].concat());
        boxed(b"trak", &[tkhd, mdia].concat())
    }

    /// An MP4 with these tracks, its movie box after the media as most encoders write it.
    fn mp4(traks: &[Vec<u8>]) -> Vec<u8> {
        let ftyp = boxed(b"ftyp", b"isom\0\0\x02\0isomavc1");
        let mdat = boxed(b"mdat", &[0x1A; 200]);
        let mut movie = boxed(b"mvhd", &[0; 100]);
        movie.extend(traks.concat());
        [ftyp, mdat, boxed(b"moov", &movie)].concat()
    }

    /// An EBML header with the DocType `doc_type`, as MakeVideo.swift writes `header.webm`.
    fn ebml(doc_type: &[u8]) -> Vec<u8> {
        let length = 0x80 | u8::try_from(doc_type.len()).expect("a short name");
        let mut children = vec![0x42, 0x86, 0x81, 0x01, 0x42, 0xF7, 0x81, 0x01, 0x42, 0x82, length];
        children.extend_from_slice(doc_type);
        let size = 0x80 | u8::try_from(children.len()).expect("a short header");
        let mut bytes = [&[0x1A, 0x45, 0xDF, 0xA3, size][..], &children].concat();
        bytes.resize(64, 0);
        bytes
    }

    #[test]
    fn a_webm_is_refused_whatever_its_name_says() {
        let scratch = Scratch::new("webm");
        for doc_type in [&b"webm"[..], b"matroska"] {
            for name in ["a.webm", "a.mp4", "a.mkv", "a"] {
                assert_eq!(
                    scratch.read(name, &ebml(doc_type), true),
                    Some(Refusal::Matroska),
                    "{name}"
                );
            }
        }
        // Another EBML document is not one of these.
        assert_eq!(read(&ebml(b"other")), None);
    }

    #[test]
    fn an_h264_mp4_is_not_refused() {
        let scratch = Scratch::new("h264");
        let movie = mp4(&[trak(b"vide", b"avc1", true), trak(b"soun", b"mp4a", true)]);
        for name in ["a.mp4", "a.webm", "a.mov"] {
            assert_eq!(scratch.read(name, &movie, false), None, "{name}");
        }
        // A sound track of any codec says nothing about the picture, and HEVC plays.
        assert_eq!(
            read(&mp4(&[trak(b"soun", b"vp09", true), trak(b"vide", b"hvc1", true)])),
            None
        );
    }

    #[test]
    fn a_vp9_track_in_an_mp4_is_refused() {
        let refused = |codec: &str| Some(Refusal::Codec(codec.to_owned()));
        assert_eq!(read(&mp4(&[trak(b"vide", b"vp09", true)])), refused("vp09"));
        assert_eq!(read(&mp4(&[trak(b"vide", b"vp08", true)])), refused("vp08"));
        // The player takes the first enabled video track, so a second one that would play does not help.
        let two = mp4(&[trak(b"vide", b"vp09", true), trak(b"vide", b"avc1", true)]);
        assert_eq!(read(&two), refused("vp09"));
        // A track that is switched off is passed over.
        let off = mp4(&[trak(b"vide", b"vp09", false), trak(b"vide", b"avc1", true)]);
        assert_eq!(read(&off), None);
        let av1 = mp4(&[trak(b"vide", b"av01", true)]);
        assert_eq!(read(&av1), refused("av01"));
        assert_eq!(refusal(&mut Cursor::new(&av1), true).expect("read"), None);
    }

    /// Counts the bytes read through it.
    struct Counted<'a> {
        inner: Cursor<&'a [u8]>,
        read: u64,
    }

    impl Read for Counted<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let count = self.inner.read(buffer)?;
            self.read += count as u64;
            Ok(count)
        }
    }

    impl Seek for Counted<'_> {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.inner.seek(to)
        }
    }

    #[test]
    fn a_cut_or_nested_file_is_read_within_its_bounds() {
        let bounded = |bytes: &[u8]| {
            let mut file = Counted {
                inner: Cursor::new(bytes),
                read: 0,
            };
            let answer = refusal(&mut file, false).expect("bytes in memory are read");
            assert!(file.read <= 1 << 20, "{} bytes read", file.read);
            answer
        };
        // Cut anywhere: only the player can tell what is left.
        let whole = mp4(&[trak(b"vide", b"vp09", true)]);
        for length in 0..whole.len() {
            assert_eq!(bounded(&whole[..length]), None, "cut at {length}");
        }
        for length in 0..20 {
            assert_eq!(bounded(&ebml(b"webm")[..length]), None, "cut at {length}");
        }

        // Sizes no box can have, in front of the movie: 0 (to the end), 1 (a 64 bit size) with sizes below its own
        // header and beyond the file, smaller than a header, and larger than the file.
        let ftyp = boxed(b"ftyp", b"isom");
        let movie = boxed(b"moov", &trak(b"vide", b"vp09", true));
        let header = |size: u32, large: Option<u64>| {
            let mut bytes = [&size.to_be_bytes()[..], b"free"].concat();
            bytes.extend(large.into_iter().flat_map(u64::to_be_bytes));
            bytes
        };
        for broken in [
            header(0, None),
            header(1, Some(0)),
            header(1, Some(15)),
            header(1, Some(u64::MAX)),
            header(1, None),
            header(7, None),
            header(u32::MAX, None),
        ] {
            assert_eq!(bounded(&[&ftyp[..], &broken, &movie].concat()), None, "{broken:?}");
        }
        // A 64 bit size that fits is a box like any other.
        let large = [header(1, Some(16)), movie.clone()].concat();
        assert_eq!(
            bounded(&[&ftyp[..], &large].concat()),
            Some(Refusal::Codec("vp09".to_owned()))
        );

        // Boxes nested without end, and more boxes side by side than a level holds.
        let mut nested = trak(b"vide", b"vp09", true);
        for _ in 0..5_000 {
            nested = boxed(b"trak", &nested);
        }
        assert_eq!(bounded(&[ftyp.clone(), boxed(b"moov", &nested)].concat()), None);
        let mut many = boxed(b"free", &[]).repeat(100);
        many.extend(trak(b"vide", b"vp09", true));
        assert_eq!(bounded(&[ftyp.clone(), boxed(b"moov", &many)].concat()), None);
        // Neither an ISO file nor EBML.
        assert_eq!(bounded(b"RIFF\0\0\0\0AVI LIST"), None);
    }
}
