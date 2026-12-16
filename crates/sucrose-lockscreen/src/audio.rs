//! The sound of a Video medium (legacy section 4.6).
//!
//! The gain curve and the Mute decision are pure; the Media Foundation reader that turns the first audio stream into float
//! PCM and the player that feeds it to WASAPI are Windows only. With Mute on (the default of a new config) no audio thread
//! exists at all: [`wants_audio`] is false and nobody calls [`AudioPlayer::start`]. A GIF has no sound.
//!
//! The player decodes the first audio stream with a source reader of its own (float PCM, at most two channels), opens the
//! default render endpoint in shared mode (the engine converts the format: auto-convert PCM at its default quality), keeps a
//! 200 ms buffer filled every 10 ms and applies the [`Gain`] per sample frame: silence rising to the stream's own level over
//! 0.6 s at the start and at the resume, falling over 0.6 s at a hold. When the video loops the sound goes back to its start
//! (the only synchronisation the legacy component has). If the device or the stream fails the sound ends and the video goes on.
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0,
//! https://github.com/grn15RenS/lock-screen-live-wallpaper (the audio engine); modified: ported from C++/Windhawk to Rust,
//! the gain follows the stream's own level (D-19).

use sucrose_core::lock_screen::MediumKind;

/// The length of every fade, in milliseconds (legacy).
pub const FADE_MS: u32 = 600;

/// The length of every fade, in seconds.
const FADE_SECONDS: f32 = 0.6;

/// True when a medium gets a sound player: a video whose Mute switch is off.
#[must_use]
pub fn wants_audio(muted: bool, kind: MediumKind) -> bool {
    !muted && kind == MediumKind::Video
}

/// The gain of the sound: it rises from silence over [`FADE_MS`] at the start and the resume and falls over [`FADE_MS`] at a hold.
#[derive(Debug, Clone, Copy)]
pub struct Gain {
    level: f32,
    target: f32,
}

impl Gain {
    /// Silence that fades in.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            level: 0.0,
            target: 1.0,
        }
    }

    /// Starts to fall to silence.
    pub fn fade_out(&mut self) {
        self.target = 0.0;
    }

    /// Starts to rise to the full level.
    pub fn fade_in(&mut self) {
        self.target = 1.0;
    }

    /// The level now, 0 to 1.
    #[must_use]
    pub fn level(&self) -> f32 {
        self.level
    }

    /// Moves the level on by `seconds` towards its target and returns it.
    pub fn step(&mut self, seconds: f32) -> f32 {
        let delta = seconds / FADE_SECONDS;
        self.level = if self.level < self.target {
            (self.level + delta).min(self.target)
        } else {
            (self.level - delta).max(self.target)
        };
        self.level
    }
}

impl Default for Gain {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
pub use wasapi::{AudioError, AudioPlayer, PcmReader};

#[cfg(windows)]
mod wasapi {
    use std::collections::VecDeque;
    use std::iter::once;
    use std::os::windows::ffi::OsStrExt as _;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::{Path, PathBuf};
    use std::slice;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::thread::JoinHandle;
    use std::time::Duration;

    use windows::Win32::Media::Audio::{
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        IAudioClient, IAudioRenderClient, IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
    };
    use windows::Win32::Media::MediaFoundation::{
        IMFSourceReader, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
        MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_ALL_STREAMS, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
        MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MFAudioFormat_Float, MFCreateMediaType,
        MFCreateSourceReaderFromURL, MFMediaType_Audio,
    };
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::core::{GUID, PCWSTR};

    use super::Gain;
    use crate::video::Runtime;

    /// The pseudo stream index of the first audio stream, as the unsigned value the reader takes.
    const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

    /// How long the sound may take to start before the player gives up waiting for it.
    const START_WAIT: Duration = Duration::from_secs(10);

    /// Why the sound could not be set up or played. No variant names a path.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
    pub enum AudioError {
        /// COM, Media Foundation or the reader could not be set up for the file.
        #[error("the sound cannot be opened (0x{code:08X})")]
        Open {
            /// The HRESULT.
            code: u32,
        },
        /// The file has no audio stream.
        #[error("the file has no audio stream")]
        NoAudio,
        /// Decoding failed.
        #[error("the sound cannot be decoded (0x{code:08X})")]
        Decode {
            /// The HRESULT.
            code: u32,
        },
        /// The default render device failed.
        #[error("the sound device failed (0x{code:08X})")]
        Device {
            /// The HRESULT.
            code: u32,
        },
        /// The sound thread did not report in time or ended without a word.
        #[error("the sound did not start")]
        NotStarted,
    }

    impl AudioError {
        /// The HRESULT, 0 when there is none.
        #[must_use]
        pub fn code(self) -> u32 {
            match self {
                Self::Open { code } | Self::Decode { code } | Self::Device { code } => code,
                Self::NoAudio | Self::NotStarted => 0,
            }
        }
    }

    fn open_error(error: &windows::core::Error) -> AudioError {
        AudioError::Open {
            code: error.code().0 as u32,
        }
    }

    fn decode_error(error: &windows::core::Error) -> AudioError {
        AudioError::Decode {
            code: error.code().0 as u32,
        }
    }

    fn device_error(error: &windows::core::Error) -> AudioError {
        AudioError::Device {
            code: error.code().0 as u32,
        }
    }

    /// The first audio stream of a file as interleaved float PCM, at most two channels.
    pub struct PcmReader {
        reader: IMFSourceReader,
        channels: u32,
        rate: u32,
        _runtime: Runtime,
    }

    impl PcmReader {
        /// Opens the first audio stream of `path` on this thread (COM and Media Foundation start here and end when the reader
        /// drops).
        ///
        /// # Errors
        /// [`AudioError`] when the file has no audio stream or Media Foundation refuses it.
        pub fn open(path: &Path) -> Result<Self, AudioError> {
            let runtime = Runtime::start().map_err(|error| AudioError::Open { code: error.code() })?;
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(once(0)).collect();
            // SAFETY: wide is a null-terminated UTF-16 string that lives through the call.
            let reader = unsafe { MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), None) }
                .map_err(|error| open_error(&error))?;
            // SAFETY: the reader is alive; only the first audio stream is read.
            unsafe { reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false) }
                .map_err(|error| open_error(&error))?;
            // SAFETY: as above.
            unsafe { reader.SetStreamSelection(AUDIO, true) }.map_err(|_| AudioError::NoAudio)?;
            // SAFETY: as above.
            let native = unsafe { reader.GetNativeMediaType(AUDIO, 0) }.map_err(|_| AudioError::NoAudio)?;
            // SAFETY: the media type is alive.
            let native_channels = unsafe { native.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS) }.unwrap_or(2);
            // SAFETY: creates a media type; the calls below set plain attributes on it.
            let wanted = unsafe { MFCreateMediaType() }.map_err(|error| open_error(&error))?;
            // SAFETY: the media type is alive.
            let described = unsafe {
                wanted
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                    .and_then(|()| wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float))
                    .and_then(|()| wanted.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32))
            };
            described.map_err(|error| open_error(&error))?;
            if native_channels > 2 {
                // More than two channels are mixed down by the reader (the device converts anything else).
                // SAFETY: the media type is alive.
                unsafe { wanted.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2) }.map_err(|error| open_error(&error))?;
            }
            // SAFETY: the reader and the media type are alive.
            unsafe { reader.SetCurrentMediaType(AUDIO, None, &wanted) }.map_err(|error| open_error(&error))?;
            // SAFETY: the reader is alive.
            let current = unsafe { reader.GetCurrentMediaType(AUDIO) }.map_err(|error| open_error(&error))?;
            // SAFETY: the media type is alive.
            let channels =
                unsafe { current.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS) }.map_err(|error| open_error(&error))?;
            // SAFETY: as above.
            let rate =
                unsafe { current.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND) }.map_err(|error| open_error(&error))?;
            if channels == 0 || channels > 2 || rate == 0 {
                return Err(AudioError::Open { code: 0 });
            }
            Ok(Self {
                reader,
                channels,
                rate,
                _runtime: runtime,
            })
        }

        /// The number of interleaved channels.
        #[must_use]
        pub fn channels(&self) -> u32 {
            self.channels
        }

        /// The sample rate in Hz.
        #[must_use]
        pub fn sample_rate(&self) -> u32 {
            self.rate
        }

        /// Reads the next samples into `out` (it may stay empty when the stream has a gap); true when the stream ended.
        ///
        /// # Errors
        /// [`AudioError`] when decoding fails.
        pub fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, AudioError> {
            out.clear();
            let mut flags = 0_u32;
            let mut sample = None;
            // SAFETY: the reader is alive and the out pointers are valid for the call.
            unsafe {
                self.reader
                    .ReadSample(AUDIO, 0, None, Some(&mut flags), None, Some(&mut sample))
            }
            .map_err(|error| decode_error(&error))?;
            if flags & (MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                return Err(AudioError::Decode { code: 0 });
            }
            if let Some(sample) = sample {
                // SAFETY: the sample is alive.
                let buffer = unsafe { sample.ConvertToContiguousBuffer() }.map_err(|error| decode_error(&error))?;
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut length = 0_u32;
                // SAFETY: the buffer is alive; both out pointers are valid.
                unsafe { buffer.Lock(&mut data, None, Some(&mut length)) }.map_err(|error| decode_error(&error))?;
                if !data.is_null() {
                    // SAFETY: Lock returned length valid bytes at data, which stay valid until the Unlock below.
                    let bytes = unsafe { slice::from_raw_parts(data, length as usize) };
                    out.extend(bytes.as_chunks::<4>().0.iter().map(|word| f32::from_le_bytes(*word)));
                }
                // SAFETY: balances the Lock above; the slice is not used after it.
                let _ = unsafe { buffer.Unlock() };
            }
            Ok(flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0)
        }

        /// Goes back to the start of the stream.
        ///
        /// # Errors
        /// [`AudioError`] when the source cannot seek.
        pub fn rewind(&mut self) -> Result<(), AudioError> {
            let start = PROPVARIANT::from(0_i64);
            // SAFETY: the reader is alive; a null time format means 100 ns units.
            unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &start) }.map_err(|error| decode_error(&error))
        }
    }

    /// What the player's thread is told.
    #[derive(Default)]
    struct Control {
        stop: AtomicBool,
        hold: AtomicBool,
        rewind: AtomicBool,
    }

    /// The default render endpoint, opened for the stream's format.
    struct Render {
        client: IAudioClient,
        render: IAudioRenderClient,
        buffer_frames: u32,
    }

    impl Render {
        fn open(channels: u32, rate: u32) -> Result<Self, AudioError> {
            // SAFETY: plain COM creation on a thread that has COM running.
            let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|error| device_error(&error))?;
            // SAFETY: the enumerator is alive.
            let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }
                .map_err(|error| device_error(&error))?;
            // SAFETY: the device is alive.
            let client: IAudioClient =
                unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(|error| device_error(&error))?;
            let format = WAVEFORMATEX {
                wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
                nChannels: channels as u16,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * channels * 4,
                nBlockAlign: (channels * 4) as u16,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            // SAFETY: the client is alive and the format describes the float frames this thread writes; the engine converts
            // them to the endpoint's own format (auto-convert PCM). 2_000_000 units of 100 ns are the 200 ms buffer.
            unsafe {
                client.Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    2_000_000,
                    0,
                    &raw const format,
                    None,
                )
            }
            .map_err(|error| device_error(&error))?;
            // SAFETY: the client is initialized.
            let buffer_frames = unsafe { client.GetBufferSize() }.map_err(|error| device_error(&error))?;
            // SAFETY: the client is initialized.
            let render: IAudioRenderClient = unsafe { client.GetService() }.map_err(|error| device_error(&error))?;
            Ok(Self {
                client,
                render,
                buffer_frames,
            })
        }
    }

    /// Feeds the device until told to stop (or until something fails).
    fn feed(pcm: &mut PcmReader, render: &Render, control: &Control) -> Result<(), AudioError> {
        let channels = pcm.channels() as usize;
        let rate = pcm.sample_rate();
        let step = 1.0 / rate as f32;
        // Keep about 100 ms decoded ahead of the device.
        let want = (rate as usize / 10) * channels;
        let mut queue: VecDeque<f32> = VecDeque::new();
        let mut chunk = Vec::new();
        let mut gain = Gain::new();
        let mut ended = false;
        while !control.stop.load(Ordering::SeqCst) {
            if control.rewind.swap(false, Ordering::SeqCst) {
                pcm.rewind()?;
                queue.clear();
                ended = false;
                // SAFETY: the client is initialized; stopping and resetting a stopped stream is allowed.
                unsafe {
                    render.client.Stop().map_err(|error| device_error(&error))?;
                    render.client.Reset().map_err(|error| device_error(&error))?;
                    render.client.Start().map_err(|error| device_error(&error))?;
                }
            }
            let held = control.hold.load(Ordering::SeqCst);
            if held {
                gain.fade_out();
            } else {
                gain.fade_in();
            }
            if !(held && gain.level() <= 0.0) {
                while !ended && queue.len() < want {
                    ended = pcm.read(&mut chunk)?;
                    queue.extend(chunk.iter().copied());
                    if chunk.is_empty() {
                        break;
                    }
                }
                // SAFETY: the client is initialized and started.
                let padding = unsafe { render.client.GetCurrentPadding() }.map_err(|error| device_error(&error))?;
                let free = (render.buffer_frames.saturating_sub(padding)) as usize;
                let frames = free.min(queue.len() / channels);
                if frames > 0 {
                    // SAFETY: the render client is initialized; frames does not exceed the free space it reported.
                    let data =
                        unsafe { render.render.GetBuffer(frames as u32) }.map_err(|error| device_error(&error))?;
                    // SAFETY: GetBuffer returned room for frames frames of channels float values; nothing else touches it
                    // until the ReleaseBuffer below.
                    let out = unsafe { slice::from_raw_parts_mut(data.cast::<f32>(), frames * channels) };
                    for frame in out.chunks_exact_mut(channels) {
                        let level = gain.step(step);
                        for sample in frame {
                            *sample = queue.pop_front().unwrap_or(0.0) * level;
                        }
                    }
                    // SAFETY: balances the GetBuffer above with the same frame count.
                    unsafe { render.render.ReleaseBuffer(frames as u32, 0) }.map_err(|error| device_error(&error))?;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    /// The body of the sound thread: sets everything up, reports once, and feeds until stopped.
    fn play(path: &Path, control: &Control, ready: &mpsc::Sender<Result<(), AudioError>>) {
        // The apartment outlives every object below (it drops last).
        let _runtime = match Runtime::start() {
            Ok(runtime) => runtime,
            Err(error) => {
                let _ = ready.send(Err(AudioError::Open { code: error.code() }));
                return;
            }
        };
        let mut pcm = match PcmReader::open(path) {
            Ok(pcm) => pcm,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        let render = match Render::open(pcm.channels(), pcm.sample_rate()) {
            Ok(render) => render,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        // SAFETY: the client is initialized.
        if let Err(error) = unsafe { render.client.Start() } {
            let _ = ready.send(Err(device_error(&error)));
            return;
        }
        let _ = ready.send(Ok(()));
        // A failure of the sound ends the sound and nothing else: the video goes on.
        let _ = feed(&mut pcm, &render, control);
        // SAFETY: the client is initialized; a stream that is not running is not an error worth reporting.
        let _ = unsafe { render.client.Stop() };
    }

    /// The sound of a video: a thread that decodes the first audio stream and plays it on the default render endpoint.
    pub struct AudioPlayer {
        control: Arc<Control>,
        thread: Option<JoinHandle<()>>,
    }

    impl AudioPlayer {
        /// Starts the sound of the video at `path`: silent at first, fading in over 0.6 s. Waits (at most 10 s) until the
        /// device is open.
        ///
        /// # Errors
        /// [`AudioError`] when the file has no audio stream, Media Foundation or the device fails.
        pub fn start(path: &Path) -> Result<Self, AudioError> {
            let control = Arc::new(Control::default());
            let (tx, rx) = mpsc::channel();
            let thread = std::thread::Builder::new()
                .name("sucrose-lockscreen-audio".into())
                .spawn({
                    let control = Arc::clone(&control);
                    let path: PathBuf = path.to_path_buf();
                    move || {
                        if catch_unwind(AssertUnwindSafe(|| play(&path, &control, &tx))).is_err() {
                            let _ = tx.send(Err(AudioError::NotStarted));
                        }
                    }
                })
                .map_err(|_| AudioError::NotStarted)?;
            match rx.recv_timeout(START_WAIT) {
                Ok(Ok(())) => Ok(Self {
                    control,
                    thread: Some(thread),
                }),
                Ok(Err(error)) => {
                    let _ = thread.join();
                    Err(error)
                }
                Err(_) => {
                    // The thread is told to stop and left to finish on its own: never wait for a device that hangs.
                    control.stop.store(true, Ordering::SeqCst);
                    Err(AudioError::NotStarted)
                }
            }
        }

        /// Fades the sound out (the lock screen is idle).
        pub fn hold(&self) {
            self.control.hold.store(true, Ordering::SeqCst);
        }

        /// Fades the sound in again.
        pub fn resume(&self) {
            self.control.hold.store(false, Ordering::SeqCst);
        }

        /// Goes back to the start of the sound (the video looped).
        pub fn rewind(&self) {
            self.control.rewind.store(true, Ordering::SeqCst);
        }

        /// Stops the sound and waits for its thread.
        pub fn stop(mut self) {
            self.end();
        }

        fn end(&mut self) {
            self.control.stop.store(true, Ordering::SeqCst);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    impl Drop for AudioPlayer {
        fn drop(&mut self) {
            self.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gain_fades_in_and_out_over_six_tenths_of_a_second() {
        let near = |left: f32, right: f32| (left - right).abs() < 1e-3;
        let mut gain = Gain::new();
        assert!(near(gain.level(), 0.0), "the sound starts silent");
        assert!(near(gain.step(0.3), 0.5), "half way after 300 ms");
        assert!(near(gain.step(0.3), 1.0), "full after 600 ms");
        assert!(near(gain.step(0.3), 1.0), "and no louder");
        gain.fade_out();
        assert!(near(gain.step(0.3), 0.5));
        assert!(near(gain.step(0.3), 0.0));
        assert!(near(gain.step(0.3), 0.0), "and no quieter");
        // A resume in the middle of a fade goes on from where the level is.
        gain.fade_in();
        assert!(near(gain.step(0.15), 0.25));
        gain.fade_out();
        assert!(near(gain.step(0.15), 0.0));
        // Many small steps (one per sample frame) end on the same level.
        let mut fine = Gain::new();
        for _ in 0..600 {
            fine.step(0.001);
        }
        assert!(near(fine.level(), 1.0));
        assert_eq!(FADE_MS, 600);
    }

    #[test]
    fn mute_starts_no_audio() {
        // Mute on (the default of a new config) starts no audio thread, whatever the medium is.
        assert!(!wants_audio(true, MediumKind::Video));
        assert!(!wants_audio(true, MediumKind::Gif));
        // A GIF has no sound.
        assert!(!wants_audio(false, MediumKind::Gif));
        assert!(wants_audio(false, MediumKind::Video));
    }
}
