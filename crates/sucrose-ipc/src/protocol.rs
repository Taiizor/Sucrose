//! The messages the service and its renderers exchange (D-009, D-021).
//!
//! Frames carry postcard-encoded values, and postcard encodes an enum variant by its index. Variants are therefore
//! **only ever appended** at the end of these enums, never inserted, reordered or removed; a renderer and a service
//! of different builds then still agree on every variant they both know. [`PROTOCOL_VERSION`] is bumped only for a
//! change that appending cannot express.

use serde::{Deserialize, Serialize};
use sucrose_core::{
    compatible::DataGroup,
    settings::{EngineType, InputType, PauseKind, Stretch},
    theme::WallpaperType,
};
use sucrose_engine_web::{args::Switch, profile::ProfileKind};

use crate::portal::{Launch, PortalPage};

/// Version of this protocol, sent in [`ToService::Hello`] so the service can refuse a renderer it cannot talk to.
pub const PROTOCOL_VERSION: u16 = 18;

/// Messages from a renderer to the service.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ToService {
    /// First message of every connection: who is calling and which protocol it speaks.
    Hello {
        /// The renderer's [`PROTOCOL_VERSION`].
        protocol_version: u16,
        /// Process id of the renderer; the service only accepts the processes it started itself.
        pid: u32,
        /// Renderer slot the service chose on the command line (`sucrose --render <slot>`).
        slot: u8,
    },
    /// The renderer could not start its wallpaper and is about to exit: what went wrong, for the log and the tray
    /// tooltip, and how the user can repair it.
    Failed {
        /// One sentence saying what failed.
        reason: String,
        /// One sentence saying what the user can do about it.
        hint: String,
    },
    /// The wallpaper is playing.
    Playing,
    /// The master's playback clock, about once a second and right after a seek, loop wrap, pause or resume. The
    /// service relays it to the followers and ignores it from any renderer that is not the master (D-02).
    Clock(ClockTick),
    /// First message of a Portal's connection (D-033): which Portal protocol it speaks, who it is and which page it
    /// was opened on. The service answers with a [`crate::portal::PortalEvent`].
    PortalHello {
        /// The Portal's [`crate::portal::PORTAL_PROTOCOL_VERSION`].
        portal_protocol_version: u16,
        /// Process id of the Portal, reported to a second Portal that finds this one open.
        pid: u32,
        /// The page the Portal was asked to open on.
        page: Option<PortalPage>,
    },
    /// First message of a launcher's connection: what it asks of the service.
    Launch(Launch),
    /// The groups of system data the renderer's page needs, sent once after the page loaded (D-24). The service
    /// samples a group only while a running page wants it, and answers with [`ToRenderer::Data`] snapshots.
    DataWanted(Vec<DataGroup>),
    /// The answer to a [`ToRenderer::OpenDevTools`]: whether the engine showed its developer tools. The service turns it
    /// into the Portal's [`crate::portal::PortalEvent::DevToolsResult`].
    DevToolsOpened(bool),
}

/// Messages from the service to a renderer.
// The assignment is sent once per renderer; the other messages are small and frequent, but boxing the assignment would
// touch every site that builds or reads one for no gain at run time.
#[allow(clippy::large_enum_variant)]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum ToRenderer {
    /// Stop and exit.
    Close,
    /// What to show and where; sent once after a valid [`ToService::Hello`].
    Assign(Assignment),
    /// Pause (`true`) or resume (`false`) playback.
    Pause(bool),
    /// Set the playback volume, 0..=100.
    SetVolume(u8),
    /// Move the surface onto this rectangle (left, top, right, bottom, physical pixels) without restarting playback:
    /// the monitor moved, was resized or changed its DPI.
    SetRect([i32; 4]),
    /// Whether this renderer is the master clock (plays the audio) or a follower; sent after every [`ToRenderer::Assign`]
    /// and whenever the election changes (D-02).
    SetRole(Role),
    /// The master's clock, for a follower to correct its drift against.
    Clock(ClockTick),
    /// Play this file instead of the current one, in the running renderer and without restarting it: the Portal's
    /// "Use" switched the wallpaper (D-26). `source` is the absolute path the service resolved after the theme gate;
    /// `settings` are the playback settings to apply on the way. `properties` and `theme_dir` name the new theme's
    /// property set so the running engine can show its values, or its defaults, without a restart (D-31 gap 2).
    LoadSource {
        /// The absolute path of the file to play.
        source: String,
        /// How to play it.
        settings: PlaybackSettings,
        /// The new theme's working copy of its property file, when that file exists; `None` when the theme has no copy
        /// yet and the engine falls back to the theme's own file or the built-in set.
        properties: Option<String>,
        /// The new theme's folder, for its own `SucroseProperties.json` and the built-in fallback.
        theme_dir: String,
    },
    /// Show the developer tools (DevTools) of the web wallpaper this renderer plays: the Portal's Open DevTools button
    /// (D-13). A renderer whose engine has no developer tools answers in its log and does nothing else.
    OpenDevTools,
    /// A snapshot of the groups the renderer asked for with [`ToService::DataWanted`]: each group with its JSON text.
    /// About ten a second while the renderer's page needs data; a renderer that is behind misses a snapshot and gets
    /// the next one.
    Data(Vec<(DataGroup, String)>),
    /// Loop (`true`) or stop at the end (`false`): the Portal's Loop Mode switch, applied to the playing wallpaper
    /// without restarting it (PLAY-01).
    SetLoop(bool),
    /// The value of the `ShuffleMode` compatible call of a web page: the Portal's Shuffle Mode switch (PLAY-01).
    SetShuffle(bool),
    /// One chunk of a payload bigger than a frame (the album art of the Audio group): chunk `seq` of `total` of blob `id`,
    /// at most [`crate::blob::BLOB_CHUNK`] bytes. The chunks of a blob come in order; [`crate::blob::Reassembler`] puts them
    /// back together.
    Blob {
        /// Which blob the chunk belongs to.
        id: u32,
        /// The chunk's place, from 0.
        seq: u16,
        /// How many chunks the blob has.
        total: u16,
        /// The chunk's bytes.
        bytes: Vec<u8>,
    },
    /// The group's shared time base: renderers of one theme on several monitors play as if they all started at this
    /// instant, so the content position of each is the time since it (D-043). Sent to the renderers of a group that
    /// grew to more than one, and again, moved forward, when a pause of the whole group ended.
    TimeBase {
        /// The instant as Unix milliseconds.
        epoch_unix_ms: u64,
    },
    /// How the wallpaper is fitted to the surface: the Portal's Stretch Mode, applied to the playing wallpaper without
    /// restarting it (DESK-05). Appended after [`ToRenderer::TimeBase`].
    SetStretch(Stretch),
    /// One property of the playing theme changed in the Portal's properties editor: the page gets its property call
    /// again for `key` with this control (PROP-02). `control` is the control object as its legacy JSON text, at most
    /// 64 KiB. The renderer never writes a property file; the service owns the working copy (Pattern 6). Appended after
    /// [`ToRenderer::SetStretch`].
    ApplyProperty {
        /// The property name, the key in the property list.
        key: String,
        /// The control as its legacy JSON object text.
        control: String,
    },
    /// How a pause is carried out from now on: the Portal's Pause Rule (`PausePerformanceType`, PLAY-05), applied to the
    /// running renderers without a restart. A pause that already holds is not redone; the next one uses it. Appended
    /// after [`ToRenderer::ApplyProperty`].
    SetPauseLevel(PauseKind),
    /// Where the surface goes and which part of a larger picture it shows from now on: a part of a split Span whose
    /// union changed, or a surface that gained or lost its picture (D-075). As [`ToRenderer::SetRect`], with
    /// [`Assignment::picture`] beside the rectangle. Only macOS renderers are sent it. Appended after
    /// [`ToRenderer::SetPauseLevel`].
    SetPicture {
        /// The surface rectangle, as [`Assignment::rect`].
        rect: [i32; 4],
        /// The picture, as [`Assignment::picture`]; `None` when the surface shows a picture of its own size again.
        picture: Option<[i32; 4]>,
    },
}

/// What a renderer does when several monitors show the same wallpaper (D-02).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The reference clock: decodes and plays the audio and publishes its position.
    Master,
    /// Follows the master's position and plays no audio.
    Follower,
}

/// One reading of the master's clock.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct ClockTick {
    /// Playback position in seconds when the reading was taken.
    pub position_s: f64,
    /// `sucrose_platform::monotonic_ns` at that moment; every process reads the same clock.
    pub stamp_ns: u64,
    /// The master's playback speed, 1.0 normally.
    pub speed: f64,
    /// Whether the master was paused, in which case followers do not chase it.
    pub paused: bool,
    /// How many times the master looped or jumped back to the start so far.
    pub loop_gen: u32,
}

/// How the player is configured, taken from the legacy Engine.json (D-09).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaybackSettings {
    /// Playback volume, 0..=100.
    pub volume: u8,
    /// Whether the video restarts when it ends.
    pub looping: bool,
    /// How the video is fitted to the surface.
    pub stretch: Stretch,
    /// Whether the player may decode on the GPU.
    pub hardware_decoding: bool,
    /// How a pause is carried out (the migrated `PausePerformanceType`): the level every engine's pause receives.
    pub pause: PauseKind,
}

impl Default for PlaybackSettings {
    /// The legacy defaults: full volume, looping, UniformToFill, hardware decoding on.
    fn default() -> Self {
        Self {
            volume: 100,
            looping: true,
            stretch: Stretch::default(),
            hardware_decoding: true,
            pause: PauseKind::default(),
        }
    }
}

/// How the web engines are configured for a renderer, taken from the Engine section (D-12).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct WebOptions {
    /// Whether the web engine accepts invalid TLS certificates (`Engine.AllowInvalidCertificates`). Off by default: the
    /// engine validates certificates and rejects the rest.
    pub allow_invalid_certificates: bool,
    /// The user's Chromium switches for this engine (`Engine.CefArguments` or `Engine.WebArguments`, or the legacy
    /// defaults when the user's list is empty), read once when the renderer starts (D-17). Sucrose's own switches are
    /// not in here: the renderer computes them from the fields below.
    pub arguments: Vec<Switch>,
    /// `Engine.HardwareAcceleration`: decides the GPU switches of the web engine.
    pub hardware_acceleration: bool,
    /// `Engine.DeveloperMode`: the wallpaper's context menu has Inspect and F12 opens the developer tools (D-13).
    pub developer_mode: bool,
    /// `Engine.DeveloperPort`: 0 for none; otherwise the renderer of slot N listens on this port plus N (Pitfall 11).
    pub developer_port: u16,
    /// `Engine.WallpaperShuffle`: the value of the `ShuffleMode` compatible call (WAPI-02, PLAY-01).
    pub shuffle: bool,
    /// The legacy `ThemeType` name (`Dark` or `Light`) the `ThemeType` and `SystemTheme` compatible calls carry: the
    /// migrated `Portal.ThemeMode`, with `System` resolved by the service (WAPI-02).
    pub theme_type: String,
    /// `General.UserAgent` for the web engines: the `User-Agent` header and `navigator.userAgent` of every page and
    /// frame. The service decides the value when the job is made, so a change applies at the next start. Empty keeps
    /// the engine's own (legacy: `CefSettings.UserAgent` and `CoreWebView2.Settings.UserAgent`). Appended last.
    pub user_agent: String,
    /// `Engine.WebViewSmartScreen`: only WebView2 reads it. On, Sucrose's own switches leave Edge SmartScreen on
    /// (D-041); off turns it off. Read when the job is made, so a change applies at the next start. Appended last.
    pub webview_smartscreen: bool,
}

impl Default for WebOptions {
    /// Validation on, no switches, no developer tools, no user agent of its own, SmartScreen off, and the legacy
    /// defaults of the compatible calls: shuffle on and the `Dark` theme name.
    fn default() -> Self {
        Self {
            allow_invalid_certificates: false,
            arguments: Vec::new(),
            hardware_acceleration: false,
            developer_mode: false,
            developer_port: 0,
            shuffle: true,
            theme_type: "Dark".to_owned(),
            user_agent: String::new(),
            webview_smartscreen: false,
        }
    }
}

/// How input is forwarded to a web wallpaper, taken from the Engine section (WAPI-07). Read when the job is made, so a
/// change applies at the next start (04-14).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputSettings {
    /// `Engine.InputType`: which devices are forwarded.
    pub input_type: InputType,
    /// `Engine.InputDesktop`: forward only while the desktop is the foreground window.
    pub desktop_only: bool,
}

impl Default for InputSettings {
    /// The legacy defaults: mouse and keyboard, also while another window is in front.
    fn default() -> Self {
        Self {
            input_type: InputType::default(),
            desktop_only: false,
        }
    }
}

/// One wallpaper job for a renderer: a monitor and the file or page to show on it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// The renderer slot this job is for, as in [`ToService::Hello`].
    pub slot: u8,
    /// The monitor's device name.
    pub monitor: String,
    /// The surface rectangle in physical pixels: left, top, right, bottom (the monitor or its work area).
    pub rect: [i32; 4],
    /// The absolute path of the file to play, or of the page of a Web theme.
    pub source: String,
    /// How to play it.
    pub settings: PlaybackSettings,
    /// The wallpaper type the engine plays.
    pub kind: WallpaperType,
    /// The canonical legacy name of the engine that plays this wallpaper, chosen by the service (D-11). The renderer
    /// maps it with `EngineId::from_legacy` and starts that engine, or refuses one its build does not contain.
    pub engine: EngineType,
    /// The absolute path of the theme folder; a Web theme's page and its assets live under it.
    pub theme_dir: String,
    /// How the web engines behave for this job; the other engines ignore it.
    pub web: WebOptions,
    /// Which input a web wallpaper gets.
    pub input: InputSettings,
    /// The profile the renderer's web engine asks for: the service sets [`ProfileKind::Persistent`] for the primary
    /// monitor's renderer only (D-040). The other engines ignore it.
    pub web_profile: ProfileKind,
    /// The shared time base of the group this renderer belongs to, as Unix milliseconds (D-043): set only when the
    /// theme plays on more than one monitor, `None` for a wallpaper on one monitor. [`ToRenderer::TimeBase`] moves it
    /// later.
    pub time_base: Option<u64>,
    /// The absolute path of the theme's working copy of its properties (D-20), when it has one: a web engine takes its
    /// property calls from it instead of the theme's own file or the built-in set. The service computes the path under
    /// `<data_dir>/Properties`; a renderer that cannot read the file falls back to the source with one warning.
    pub properties: Option<String>,
    /// Which property set the working copy belongs to, by the legacy name that ends its file name (`Base`, `WebView`,
    /// `CefSharp`, `MpvPlayer`, or `Sucrose`), when the theme has one. `Sucrose` tells a web renderer that the set is
    /// Sucrose's own mute and volume: the renderer applies it to its audio sessions and never tells the page.
    pub properties_kind: Option<String>,
    /// The theme's `Arguments` (`SucroseInfo.json`), which only an Application renderer reads: the program gets it as one
    /// quoted argument (D-30). `None` for every other type and for a theme without arguments.
    pub arguments: Option<String>,
    /// The picture the surface shows a part of, as [`Assignment::rect`] counts: left, top, right, bottom. The engine
    /// draws all of it and the surface shows what lies over its own rectangle: a Span on an OS that shows a window on
    /// one monitor only (macOS with separate Spaces, D-075). `None` everywhere else: the picture is the surface's size.
    pub picture: Option<[i32; 4]>,
}

impl Assignment {
    /// The rectangle of the view the engine draws into: the picture when the surface shows a part of one, else the
    /// surface's own. An engine that works out a size or a position from the assignment takes this one (D-075).
    #[must_use]
    pub fn view_rect(&self) -> [i32; 4] {
        self.picture.unwrap_or(self.rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_keep_their_wire_index() {
        // Appending is the only allowed change (see the module docs): Close stays 0, Assign is 1.
        let close = postcard::to_stdvec(&ToRenderer::Close).expect("encode Close");
        let assign = postcard::to_stdvec(&ToRenderer::Assign(Assignment {
            slot: 2,
            monitor: "M".to_owned(),
            rect: [0, 0, 10, 20],
            source: "a.mp4".to_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Video,
            engine: EngineType::MpvPlayerLive,
            theme_dir: "C:\\themes\\a".to_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            web_profile: ProfileKind::Ephemeral,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: None,
        }))
        .expect("encode Assign");

        assert_eq!(close, [0]);
        assert_eq!(assign[0], 1);
    }

    #[test]
    fn to_service_variants_keep_their_wire_index() {
        let hello = postcard::to_stdvec(&ToService::Hello {
            protocol_version: PROTOCOL_VERSION,
            pid: 1,
            slot: 0,
        })
        .expect("encode Hello");
        let failed = postcard::to_stdvec(&ToService::Failed {
            reason: "r".to_owned(),
            hint: "h".to_owned(),
        })
        .expect("encode Failed");
        let playing = postcard::to_stdvec(&ToService::Playing).expect("encode Playing");

        assert_eq!(hello[0], 0);
        assert_eq!(failed[0], 1);
        assert_eq!(playing, [2]);
    }

    #[test]
    fn portal_hello_and_launch_keep_their_wire_index_and_survive_the_wire() {
        let hello = ToService::PortalHello {
            portal_protocol_version: crate::portal::PORTAL_PROTOCOL_VERSION,
            pid: 7,
            page: Some(PortalPage::General),
        };
        let launch = ToService::Launch(Launch::OpenPortal { page: None });

        // Appended after Hello (0), Failed (1), Playing (2) and Clock (3).
        let bytes = postcard::to_stdvec(&hello).expect("encode");
        assert_eq!(bytes[0], 4);
        assert_eq!(postcard::from_bytes::<ToService>(&bytes).expect("decode"), hello);
        let bytes = postcard::to_stdvec(&launch).expect("encode");
        assert_eq!(bytes[0], 5);
        assert_eq!(postcard::from_bytes::<ToService>(&bytes).expect("decode"), launch);
    }

    #[test]
    fn pause_and_volume_keep_their_wire_index_and_survive_the_wire() {
        for message in [
            ToRenderer::Pause(true),
            ToRenderer::Pause(false),
            ToRenderer::SetVolume(40),
        ] {
            let bytes = postcard::to_stdvec(&message).expect("encode");
            assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
        }
        // Appended after Close (0) and Assign (1).
        assert_eq!(postcard::to_stdvec(&ToRenderer::Pause(true)).expect("encode")[0], 2);
        assert_eq!(postcard::to_stdvec(&ToRenderer::SetVolume(40)).expect("encode")[0], 3);
    }

    #[test]
    fn set_rect_keeps_its_wire_index_and_survives_the_wire() {
        let message = ToRenderer::SetRect([-1920, 0, 0, 1080]);

        let bytes = postcard::to_stdvec(&message).expect("encode");

        // Appended after Close (0), Assign (1), Pause (2) and SetVolume (3).
        assert_eq!(bytes[0], 4);
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
    }

    #[test]
    fn set_picture_keeps_its_wire_index_and_survives_the_wire() {
        for picture in [Some([-1920, 0, 1920, 1080]), None] {
            let message = ToRenderer::SetPicture {
                rect: [-1920, 0, 0, 1080],
                picture,
            };

            let bytes = postcard::to_stdvec(&message).expect("encode");

            // Appended after SetPauseLevel (16).
            assert_eq!(bytes[0], 17);
            assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
        }
    }

    #[test]
    fn an_assignment_with_a_picture_survives_the_wire() {
        let assignment = Assignment {
            slot: 1,
            monitor: "CGDisplay2".to_owned(),
            rect: [1920, 0, 3286, 768],
            source: "/themes/clip.mp4".to_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Video,
            engine: EngineType::MpvPlayerLive,
            theme_dir: "/themes".to_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            web_profile: ProfileKind::Ephemeral,
            time_base: Some(1),
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: Some([0, 0, 3286, 1080]),
        };
        assert_eq!(
            assignment.view_rect(),
            [0, 0, 3286, 1080],
            "the engine draws the whole picture"
        );
        let whole = Assignment {
            picture: None,
            ..assignment.clone()
        };
        assert_eq!(whole.view_rect(), whole.rect);
        let message = ToRenderer::Assign(assignment);

        let bytes = postcard::to_stdvec(&message).expect("encode");

        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
    }

    #[test]
    fn clock_and_role_messages_keep_their_wire_index_and_survive_the_wire() {
        let tick = ClockTick {
            position_s: 12.5,
            stamp_ns: 987_654_321,
            speed: 1.0,
            paused: false,
            loop_gen: 3,
        };
        let to_service = ToService::Clock(tick);
        let role = ToRenderer::SetRole(Role::Follower);
        let clock = ToRenderer::Clock(tick);

        // Appended after Hello (0), Failed (1), Playing (2) and after SetRect (4).
        let bytes = postcard::to_stdvec(&to_service).expect("encode");
        assert_eq!(bytes[0], 3);
        assert_eq!(postcard::from_bytes::<ToService>(&bytes).expect("decode"), to_service);
        let bytes = postcard::to_stdvec(&role).expect("encode");
        assert_eq!(bytes[0], 5);
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), role);
        let bytes = postcard::to_stdvec(&clock).expect("encode");
        assert_eq!(bytes[0], 6);
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), clock);
    }

    #[test]
    fn load_source_keeps_its_wire_index_and_survives_the_wire() {
        for properties in [Some("C:\\data\\Properties\\abc.json".to_owned()), None] {
            let message = ToRenderer::LoadSource {
                source: "C:\\themes\\other.mp4".to_owned(),
                settings: PlaybackSettings::default(),
                properties,
                theme_dir: "C:\\themes".to_owned(),
            };

            let bytes = postcard::to_stdvec(&message).expect("encode");

            // Appended after Close (0), Assign (1), Pause (2), SetVolume (3), SetRect (4), SetRole (5) and Clock (6).
            assert_eq!(bytes[0], 7);
            assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
        }
    }

    #[test]
    fn a_failure_report_survives_the_wire() {
        let message = ToService::Failed {
            reason: "libmpv could not be found".to_owned(),
            hint: "reinstall".to_owned(),
        };

        let bytes = postcard::to_stdvec(&message).expect("encode");

        assert_eq!(postcard::from_bytes::<ToService>(&bytes).expect("decode"), message);
    }

    #[test]
    fn an_assignment_survives_the_wire() {
        let message = ToRenderer::Assign(Assignment {
            slot: 0,
            monitor: "\\\\.\\DISPLAY1".to_owned(),
            rect: [-1920, 0, 0, 1080],
            source: "C:\\themes\\clip.mp4".to_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Video,
            engine: EngineType::MpvPlayerLive,
            theme_dir: "C:\\themes".to_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            web_profile: ProfileKind::Ephemeral,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: None,
        });

        let bytes = postcard::to_stdvec(&message).expect("encode");

        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
    }

    #[test]
    fn an_assignment_with_the_persistent_web_profile_survives_the_wire() {
        let message = ToRenderer::Assign(Assignment {
            slot: 0,
            monitor: "\\\\.\\DISPLAY1".to_owned(),
            rect: [0, 0, 1920, 1080],
            source: "C:\\themes\\hello\\index.html".to_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Web,
            engine: EngineType::CefSharpLive,
            theme_dir: "C:\\themes\\hello".to_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            web_profile: ProfileKind::Persistent,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: None,
        });

        let bytes = postcard::to_stdvec(&message).expect("encode");

        assert_eq!(bytes[0], 1, "Assign keeps its wire index");
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
    }

    #[test]
    fn a_web_assignment_survives_the_wire() {
        let message = ToRenderer::Assign(Assignment {
            slot: 1,
            monitor: "\\\\.\\DISPLAY9".to_owned(),
            rect: [0, 0, 1920, 1080],
            source: "C:\\themes\\hello\\index.html".to_owned(),
            settings: PlaybackSettings::default(),
            kind: WallpaperType::Web,
            engine: EngineType::CefSharpLive,
            theme_dir: "C:\\themes\\hello".to_owned(),
            web: WebOptions {
                allow_invalid_certificates: true,
                arguments: vec![
                    Switch::with_value("autoplay-policy", "no-user-gesture-required"),
                    Switch::flag("no-sandbox"),
                ],
                hardware_acceleration: true,
                developer_mode: true,
                developer_port: 9222,
                shuffle: false,
                theme_type: "Light".to_owned(),
                user_agent: "Sucrose/2.4 (Windows NT 10.0; Wallpaper Engine) SucroseWebKit".to_owned(),
                webview_smartscreen: true,
            },
            input: InputSettings {
                input_type: InputType::OnlyKeyboard,
                desktop_only: true,
            },
            web_profile: ProfileKind::Persistent,
            time_base: None,
            properties: None,
            properties_kind: None,
            arguments: None,
            picture: None,
        });

        let bytes = postcard::to_stdvec(&message).expect("encode");

        assert_eq!(bytes[0], 1);
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
    }

    #[test]
    fn open_dev_tools_keeps_its_wire_index_and_survives_the_wire() {
        let bytes = postcard::to_stdvec(&ToRenderer::OpenDevTools).expect("encode");

        // Appended after Close (0), Assign (1), Pause (2), SetVolume (3), SetRect (4), SetRole (5), Clock (6) and
        // LoadSource (7).
        assert_eq!(bytes, [8]);
        assert_eq!(
            postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"),
            ToRenderer::OpenDevTools
        );
    }

    #[test]
    fn data_wanted_and_data_keep_their_wire_index_and_survive_the_wire() {
        let wanted = ToService::DataWanted(vec![DataGroup::Date, DataGroup::Processor]);
        let data = ToRenderer::Data(vec![(DataGroup::Date, "{\"Day\":1}".to_owned())]);

        // Appended after Hello (0), Failed (1), Playing (2), Clock (3), PortalHello (4) and Launch (5), and after
        // Close (0) .. OpenDevTools (8).
        let bytes = postcard::to_stdvec(&wanted).expect("encode");
        assert_eq!(bytes[0], 6);
        assert_eq!(postcard::from_bytes::<ToService>(&bytes).expect("decode"), wanted);
        let bytes = postcard::to_stdvec(&data).expect("encode");
        assert_eq!(bytes[0], 9);
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), data);
    }

    #[test]
    fn dev_tools_opened_keeps_its_wire_index_and_survives_the_wire() {
        for opened in [false, true] {
            let message = ToService::DevToolsOpened(opened);
            let bytes = postcard::to_stdvec(&message).expect("encode");

            // Appended after Hello (0) .. DataWanted (6).
            assert_eq!(bytes[0], 7);
            assert_eq!(postcard::from_bytes::<ToService>(&bytes).expect("decode"), message);
        }
    }

    #[test]
    fn set_loop_and_set_shuffle_keep_their_wire_index_and_survive_the_wire() {
        for (message, index) in [
            (ToRenderer::SetLoop(false), 10),
            (ToRenderer::SetLoop(true), 10),
            (ToRenderer::SetShuffle(false), 11),
            (ToRenderer::SetShuffle(true), 11),
        ] {
            let bytes = postcard::to_stdvec(&message).expect("encode");

            // Appended after Close (0) .. OpenDevTools (8) and Data (9).
            assert_eq!(bytes[0], index, "{message:?}");
            assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
        }
    }

    #[test]
    fn blob_keeps_its_wire_index_and_survives_the_wire() {
        let message = ToRenderer::Blob {
            id: 7,
            seq: 1,
            total: 3,
            bytes: vec![1, 2, 3],
        };
        let bytes = postcard::to_stdvec(&message).expect("encode");

        // Appended after SetLoop (10) and SetShuffle (11).
        assert_eq!(bytes[0], 12);
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
    }

    #[test]
    fn time_base_keeps_its_wire_index_and_survives_the_wire() {
        let message = ToRenderer::TimeBase {
            epoch_unix_ms: 1_764_345_600_123,
        };
        let bytes = postcard::to_stdvec(&message).expect("encode");

        // Appended after Blob (12).
        assert_eq!(bytes[0], 13);
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
    }

    #[test]
    fn set_stretch_keeps_its_wire_index_and_survives_the_wire() {
        for stretch in Stretch::ALL {
            let message = ToRenderer::SetStretch(*stretch);
            let bytes = postcard::to_stdvec(&message).expect("encode");

            // Appended after TimeBase (13).
            assert_eq!(bytes[0], 14, "{message:?}");
            assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
        }
    }

    #[test]
    fn apply_property_keeps_its_wire_index_and_survives_the_wire() {
        let message = ToRenderer::ApplyProperty {
            key: "amount".to_owned(),
            control: "{\"type\":\"slider\",\"value\":2.5}".to_owned(),
        };
        let bytes = postcard::to_stdvec(&message).expect("encode");

        // Appended after SetStretch (14).
        assert_eq!(bytes[0], 15);
        assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
    }

    #[test]
    fn set_pause_level_keeps_its_wire_index_and_survives_the_wire() {
        for kind in PauseKind::ALL {
            let message = ToRenderer::SetPauseLevel(*kind);
            let bytes = postcard::to_stdvec(&message).expect("encode");

            // Appended after ApplyProperty (15).
            assert_eq!(bytes[0], 16, "{message:?}");
            assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
        }
    }

    #[test]
    fn an_assignment_carries_the_time_base_of_its_group_or_none() {
        for time_base in [None, Some(1_764_345_600_123_u64)] {
            let message = ToRenderer::Assign(Assignment {
                slot: 1,
                monitor: "\\\\.\\DISPLAY9".to_owned(),
                rect: [1920, 0, 3840, 1080],
                source: "C:\\themes\\a.gif".to_owned(),
                settings: PlaybackSettings::default(),
                kind: WallpaperType::Gif,
                engine: EngineType::XavierLive,
                theme_dir: "C:\\themes".to_owned(),
                web: WebOptions::default(),
                input: InputSettings::default(),
                web_profile: ProfileKind::Ephemeral,
                time_base,
                properties: None,
                properties_kind: None,
                arguments: None,
                picture: None,
            });
            let bytes = postcard::to_stdvec(&message).expect("encode");

            assert_eq!(bytes[0], 1, "Assign keeps its wire index");
            assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
        }
    }

    #[test]
    fn an_assignment_carries_the_working_copy_of_its_properties_or_none() {
        for properties in [None, Some("C:\\Sucrose\\Properties\\callsBase".to_owned())] {
            let message = ToRenderer::Assign(Assignment {
                slot: 0,
                monitor: "M".to_owned(),
                rect: [0, 0, 10, 20],
                source: "a.html".to_owned(),
                settings: PlaybackSettings::default(),
                kind: WallpaperType::Web,
                engine: EngineType::WebViewLive,
                theme_dir: "C:\\themes\\a".to_owned(),
                web: WebOptions::default(),
                input: InputSettings::default(),
                web_profile: ProfileKind::Ephemeral,
                time_base: None,
                properties_kind: properties.as_ref().map(|_| "Sucrose".to_owned()),
                arguments: None,
                picture: None,
                properties,
            });
            let bytes = postcard::to_stdvec(&message).expect("encode");

            assert_eq!(bytes[0], 1, "Assign keeps its wire index");
            assert_eq!(postcard::from_bytes::<ToRenderer>(&bytes).expect("decode"), message);
        }
    }

    #[test]
    fn the_protocol_version_is_18_because_an_assignment_gained_the_picture() {
        assert_eq!(
            PROTOCOL_VERSION, 18,
            "Assignment.picture is a new field, which appending a variant cannot express"
        );
    }

    #[test]
    fn web_options_run_webview2_without_smartscreen_by_default() {
        assert!(!WebOptions::default().webview_smartscreen);
    }

    #[test]
    fn web_options_have_no_switches_and_no_developer_tools_by_default() {
        let options = WebOptions::default();

        assert!(options.arguments.is_empty());
        assert!(!options.developer_mode);
        assert_eq!(options.developer_port, 0, "0 means no debugging port");
    }

    #[test]
    fn web_options_carry_the_legacy_defaults_of_the_compatible_calls() {
        let options = WebOptions::default();

        assert!(options.shuffle, "WallpaperShuffle defaults to on");
        assert_eq!(options.theme_type, "Dark");
        assert_eq!(
            options.user_agent, "",
            "no user agent of its own: the engine keeps its own"
        );
    }

    #[test]
    fn web_options_validate_certificates_by_default() {
        assert!(
            !WebOptions::default().allow_invalid_certificates,
            "D-12: validation is the default"
        );
    }
}
