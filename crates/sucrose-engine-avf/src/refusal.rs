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

/// Why the built-in player cannot play `file`, or `None` when only the player can tell. `av1` says whether the Mac
/// decodes AV1 ([`av1_decoder`]).
///
/// # Errors
/// When the file cannot be read.
pub fn refusal<R: Read + Seek>(_file: &mut R, _av1: bool) -> io::Result<Option<Refusal>> {
    Ok(None)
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
