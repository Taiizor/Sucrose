//! Length-prefixed frames: a `u32` little-endian byte count, then that many bytes of postcard.
//!
//! postcard values are not self-delimiting on a stream, so every message is wrapped in a frame. The length is checked
//! against [`MAX_FRAME`] before anything is allocated, so a peer cannot make the reader reserve memory by lying.

use std::io::{Read, Write};

use serde::{Serialize, de::DeserializeOwned};

use crate::IpcError;

/// Largest frame payload either side accepts, in bytes.
pub const MAX_FRAME: u32 = 64 * 1024;

/// Writes `message` as one frame and flushes. The header and the payload go out in a single write, so that two threads
/// sharing one pipe through cloned handles can never get their halves interleaved.
pub fn write_frame<W: Write, T: Serialize>(writer: &mut W, message: &T) -> Result<(), IpcError> {
    let payload = postcard::to_stdvec(message).map_err(IpcError::Encode)?;
    let length = u32::try_from(payload.len()).map_err(|_| IpcError::FrameTooLarge(u32::MAX))?;
    if length > MAX_FRAME {
        return Err(IpcError::FrameTooLarge(length));
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&payload);
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

/// The payload size of `message` in bytes, as [`write_frame`] would send it; a message above [`MAX_FRAME`] is one the peer
/// would refuse.
///
/// # Errors
/// [`IpcError::Encode`] when the message cannot be encoded.
pub fn encoded_len<T: Serialize>(message: &T) -> Result<usize, IpcError> {
    postcard::to_stdvec(message)
        .map(|payload| payload.len())
        .map_err(IpcError::Encode)
}

/// Reads one frame and decodes it.
///
/// Returns [`IpcError::Closed`] when the peer is gone at a frame boundary (or in the middle of one),
/// [`IpcError::FrameTooLarge`] when the header announces more than [`MAX_FRAME`] bytes (nothing further is read), and
/// [`IpcError::Decode`] when the payload is not a valid `T`.
pub fn read_frame<R: Read, T: DeserializeOwned>(reader: &mut R) -> Result<T, IpcError> {
    let mut header = [0_u8; 4];
    reader.read_exact(&mut header)?;
    let length = u32::from_le_bytes(header);
    if length > MAX_FRAME {
        return Err(IpcError::FrameTooLarge(length));
    }
    // The cast cannot truncate: `length` is at most MAX_FRAME here.
    let mut payload = vec![0_u8; length as usize];
    reader.read_exact(&mut payload)?;
    postcard::from_bytes(&payload).map_err(IpcError::Decode)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::protocol::{PROTOCOL_VERSION, ToRenderer, ToService};

    fn hello() -> ToService {
        ToService::Hello {
            protocol_version: PROTOCOL_VERSION,
            pid: 4242,
            slot: 3,
        }
    }

    #[test]
    fn a_written_frame_reads_back_equal() {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &hello()).expect("write Hello");
        write_frame(&mut bytes, &ToRenderer::Close).expect("write Close");

        let mut reader = Cursor::new(bytes);
        assert_eq!(read_frame::<_, ToService>(&mut reader).expect("read Hello"), hello());
        assert_eq!(
            read_frame::<_, ToRenderer>(&mut reader).expect("read Close"),
            ToRenderer::Close
        );
    }

    /// Counts the calls to `write`, which is what a pipe turns into separate writes.
    #[derive(Default)]
    struct CountingWriter {
        writes: usize,
        bytes: Vec<u8>,
    }

    impl Write for CountingWriter {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            self.writes += 1;
            self.bytes.extend_from_slice(buffer);
            Ok(buffer.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_frame_is_written_with_one_write_so_two_writers_cannot_split_it() {
        let mut writer = CountingWriter::default();

        write_frame(&mut writer, &hello()).expect("write Hello");

        assert_eq!(writer.writes, 1, "header and payload must not be separate writes");
        let decoded: ToService = read_frame(&mut Cursor::new(writer.bytes)).expect("read it back");
        assert_eq!(decoded, hello());
    }

    #[test]
    fn a_header_above_the_limit_is_refused_without_reading_further() {
        let header = (MAX_FRAME + 1).to_le_bytes();
        let mut reader = Cursor::new(header.to_vec());

        let error = read_frame::<_, ToService>(&mut reader).expect_err("oversized frame");

        assert!(
            matches!(error, IpcError::FrameTooLarge(n) if n == MAX_FRAME + 1),
            "{error:?}"
        );
        assert_eq!(reader.position(), 4, "only the header may be consumed");
    }

    #[test]
    fn the_encoded_length_is_the_payload_a_frame_would_carry() {
        let message = ToService::Hello {
            protocol_version: PROTOCOL_VERSION,
            pid: 4242,
            slot: 3,
        };
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &message).expect("write");

        assert_eq!(encoded_len(&message).expect("length"), bytes.len() - 4);
        assert!(encoded_len(&vec![0_u8; MAX_FRAME as usize + 1]).expect("length") > MAX_FRAME as usize);
    }

    #[test]
    fn a_message_above_the_limit_is_not_written() {
        let mut bytes = Vec::new();
        let error = write_frame(&mut bytes, &vec![0_u8; MAX_FRAME as usize + 1]).expect_err("oversized message");

        assert!(matches!(error, IpcError::FrameTooLarge(_)), "{error:?}");
        assert!(bytes.is_empty(), "nothing may reach the stream");
    }

    #[test]
    fn bytes_that_are_not_a_message_fail_to_decode() {
        let mut bytes = 8_u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[0xFF; 8]);

        let error = read_frame::<_, ToService>(&mut Cursor::new(bytes)).expect_err("garbage payload");

        assert!(matches!(error, IpcError::Decode(_)), "{error:?}");
    }

    #[test]
    fn a_stream_that_ends_inside_a_frame_is_closed() {
        let mut bytes = 8_u32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[1, 2]);

        let error = read_frame::<_, ToService>(&mut Cursor::new(bytes)).expect_err("truncated frame");

        assert!(matches!(error, IpcError::Closed), "{error:?}");
    }
}
