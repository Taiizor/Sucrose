//! Dropping files onto the library (LIB-07, UI-SPEC "Drop overlay"): while a drag with files is over the Portal window on the Library
//! page, a layer covers the content area; a drop is classified like the legacy `GridLibrary_Drop` did and ends in the Create Theme
//! dialog (one file that is not an archive) or in the Theme Import dialog (anything else).
//!
//! GPUI reports a file drag to the whole window ([`gpui_kit::FileDropEvent`]): it starts an active drag whose payload is
//! [`ExternalPaths`], moves it with the pointer and ends it with Exited, or with Submit for a drop. The library view follows the
//! moves of that drag ([`DropOverlay::moved`]), draws the layer while the drag is active ([`DropOverlay::showing`]) and takes the
//! drop. A link dragged from a browser is not a file: the patched gpui-pre-windows (D-061) delivers it as the one entry of
//! [`ExternalPaths`] whose text is an http or https address. A path on Windows cannot start with `http://` (`:` is not allowed after
//! the drive), so [`classify`] tells the two apart without doubt and an address is never read, copied or imported as a file (05-51).
//!
//! The Portal never opens, runs or copies a dropped file. It reads at most [`SHORTCUT_READ_LIMIT`] bytes of one `.url` file, on a
//! background thread, and otherwise only hands paths to Create Theme or to the service, which checks them again.

use std::{
    io::Read as _,
    path::{Path, PathBuf},
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::{
    archive::is_youtube_all,
    author::{self},
    library::is_url,
    theme::WallpaperType,
};

use crate::{dialogs::create::source_extensions, i18n::tr};

/// How much of a `.url` file is read: an Internet Shortcut is a few lines, so a larger file is no shortcut (T-05-105).
pub const SHORTCUT_READ_LIMIT: u64 = 64 * 1024;

/// The distance of the outline from the edge of the content area (UI-SPEC: 8 px inset).
const OUTLINE_INSET: f32 = 8.0;

/// What a drop leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropPlan {
    /// One GIF, video, web page or program: Create Theme opens at step 2 for `kind` with the file chosen.
    CreateFile {
        /// The type the file's extension belongs to.
        kind: WallpaperType,
        /// The dropped file.
        path: PathBuf,
    },
    /// One `.url` file: its address opens Create Theme, or the file goes to Import when it holds no usable address.
    ReadShortcut(PathBuf),
    /// One address dragged from a browser (legacy `DataFormats.Text`): Create Theme opens at step 2 for `kind` with `address`.
    CreateAddress {
        /// YouTube when the legacy `IsYouTubeAll` accepts the address, else Url.
        kind: WallpaperType,
        /// The address, accepted by the legacy `IsUrl`.
        address: String,
    },
    /// An address among other entries, or one the legacy `IsUrl` refuses: nothing happens (an address is never a file to import).
    Ignore,
    /// Everything else goes to the service as ImportThemes, in the order dropped.
    Import(Vec<PathBuf>),
}

/// Classifies a drop as the legacy `GridLibrary_Drop` does: exactly one file whose extension is not `.zip` (any letter case) is a
/// `.url` file or, by its extension, a Gif, Video, Web or Application source (in that order); any other drop is an import. It reads
/// the names only: nothing is opened.
#[must_use]
pub fn classify(paths: &[PathBuf]) -> DropPlan {
    // An address entry (see the module comment) is checked before any extension rule: `https://example.com/a.url` is an address.
    if paths.iter().any(|path| is_address_entry(path)) {
        return match paths {
            [path] => path
                .to_str()
                .filter(|text| is_url(text))
                .map_or(DropPlan::Ignore, |address| DropPlan::CreateAddress {
                    kind: address_kind(address),
                    address: address.to_owned(),
                }),
            _ => DropPlan::Ignore,
        };
    }
    if let [path] = paths
        && !has_extension(path, &["zip"])
    {
        if has_extension(path, &["url"]) {
            return DropPlan::ReadShortcut(path.clone());
        }
        for kind in [
            WallpaperType::Gif,
            WallpaperType::Video,
            WallpaperType::Web,
            WallpaperType::Application,
        ] {
            if source_extensions(kind).is_some_and(|extensions| has_extension(path, extensions)) {
                return DropPlan::CreateFile {
                    kind,
                    path: path.clone(),
                };
            }
        }
    }
    DropPlan::Import(paths.to_vec())
}

/// Whether a dropped entry is an address and not a file: its text starts with `http://` or `https://` in any letter case.
fn is_address_entry(path: &Path) -> bool {
    path.to_str().is_some_and(|text| {
        ["http://", "https://"].iter().any(|scheme| {
            text.get(..scheme.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
        })
    })
}

/// Whether `path` has one of `allowed` as its extension, in any letter case.
fn has_extension(path: &Path, allowed: &[&str]) -> bool {
    path.to_str().is_some_and(|text| author::has_extension(text, allowed))
}

/// The type of the theme an address from a `.url` file creates (legacy `ProcessInitialUrl`): YouTube when the legacy
/// `IsYouTubeAll` accepts it, otherwise Url.
#[must_use]
pub fn address_kind(address: &str) -> WallpaperType {
    if is_youtube_all(address) {
        WallpaperType::YouTube
    } else {
        WallpaperType::Url
    }
}

/// The address of a `.url` file: at most [`SHORTCUT_READ_LIMIT`] bytes are read (it runs on a background thread), an unreadable or
/// oversized file or one without a usable http or https address gives `None`.
#[must_use]
pub fn read_shortcut(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(SHORTCUT_READ_LIMIT)
        .read_to_end(&mut bytes)
        .ok()?;
    author::shortcut_address(&String::from_utf8_lossy(&bytes))
}

/// What the library view knows about the file drag over its window.
#[derive(Debug, Default)]
pub struct DropOverlay {
    /// A drag with files moved over the window since the last time no drag was active.
    files: bool,
    /// The pointer of that drag is over the content area.
    over: bool,
}

impl DropOverlay {
    /// The drag moved: `over` is whether the pointer is over the content area. `true` when what is drawn changes.
    pub fn moved(&mut self, over: bool) -> bool {
        let changed = !self.files || self.over != over;
        self.files = true;
        self.over = over;
        changed
    }

    /// The drag ended (a drop or a leave).
    pub fn end(&mut self) {
        *self = Self::default();
    }

    /// Whether the layer is drawn: a drag with files is active and the caller does not `block` it (a dialog is modal, so the
    /// caller blocks while one is open). A drag that
    /// is no longer active, because it left the window or was dropped, ends the state.
    pub fn showing(&mut self, block: bool, cx: &App) -> bool {
        if !cx.has_active_drag() {
            self.end();
        }
        self.files && !block
    }

    /// The layer over the content area. `connected` is whether the Portal is registered with the service: while it is not the
    /// layer shows the disconnected line instead of the invitation and the drop is refused.
    pub fn element(&self, connected: bool, cx: &App) -> AnyElement {
        let colors = cx.theme();
        let (muted, accent, background) = (colors.muted_foreground, colors.primary, colors.background);
        // The same inset on every edge and a layer that covers the whole area: no edge is physical in a meaning that mirrors.
        let outline = v_flex()
            .debug_selector(|| "drop-outline".to_string())
            .absolute()
            .top(px(OUTLINE_INSET))
            .left(px(OUTLINE_INSET)) // rtl: physical
            .right(px(OUTLINE_INSET)) // rtl: physical
            .bottom(px(OUTLINE_INSET))
            .rounded(px(12.))
            .border_2()
            // At rest the outline is dashed in the muted text color; while the pointer is over it, it is solid in the accent.
            .when(!self.over, |outline| outline.border_dashed().border_color(muted))
            .when(self.over, |outline| outline.border_color(accent))
            .items_center()
            .justify_center()
            .gap_2()
            .p_4()
            .child(Icon::new(IconName::Upload).with_size(px(24.)).text_color(muted))
            .when(connected, |outline| {
                outline
                    .child(
                        div()
                            .debug_selector(|| "drop-title".to_string())
                            .max_w_full()
                            .text_center()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Portal.LibraryDrop.Title")),
                    )
                    .child(
                        div()
                            .debug_selector(|| "drop-body".to_string())
                            .max_w_full()
                            .text_center()
                            .text_sm()
                            .text_color(muted)
                            .child(tr("Portal.LibraryDrop.Body")),
                    )
            })
            .when(!connected, |outline| {
                outline.child(
                    div()
                        .debug_selector(|| "drop-disconnected".to_string())
                        .max_w_full()
                        .text_center()
                        .text_sm()
                        .child(tr("Portal.LibraryDrop.Disconnected")),
                )
            });
        // Not a tab stop: no focus handle, no tab index.
        div()
            .debug_selector(|| "drop-overlay".to_string())
            .absolute()
            .top_0()
            .left_0() // rtl: physical
            .size_full()
            .bg(background.opacity(0.78))
            .child(outline)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sucrose_core::theme::WallpaperType;

    use super::{DropPlan, SHORTCUT_READ_LIMIT, address_kind, classify, read_shortcut};
    use crate::i18n::tr;

    /// The three texts of the overlay resolve to the UI-SPEC copy (the other languages follow in 05-52 and 05-53).
    #[test]
    fn drop_every_text_resolves() {
        for (key, text) in [
            ("Portal.LibraryDrop.Title", "Drop files to add them."),
            (
                "Portal.LibraryDrop.Body",
                "Themes (.zip), GIFs, videos, web pages, applications and links (.url) are accepted.",
            ),
            (
                "Portal.LibraryDrop.Disconnected",
                "Sucrose can't add themes until it is connected.",
            ),
        ] {
            let drawn = tr(key);
            assert_ne!(drawn.as_ref(), key, "{key} has no text");
            assert_eq!(drawn.as_ref(), text, "{key}");
        }
    }

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn drop_one_gif_video_page_or_program_creates() {
        for (name, kind) in [
            ("C:/Drop/Moving Picture.gif", WallpaperType::Gif),
            ("C:/Drop/Moving Picture.GIF", WallpaperType::Gif),
            ("C:/Drop/clip.mp4", WallpaperType::Video),
            ("C:/Drop/clip.MKV", WallpaperType::Video),
            ("C:/Drop/index.html", WallpaperType::Web),
            ("C:/Drop/index.XHTML", WallpaperType::Web),
            ("C:/Drop/tool.exe", WallpaperType::Application),
            ("C:/Drop/setup.MSI", WallpaperType::Application),
        ] {
            assert_eq!(
                classify(&paths(&[name])),
                DropPlan::CreateFile {
                    kind,
                    path: PathBuf::from(name)
                },
                "{name}"
            );
        }
    }

    #[test]
    fn drop_one_url_file_reads_its_address() {
        for name in ["C:/Drop/Link.url", "C:/Drop/Link.URL"] {
            assert_eq!(
                classify(&paths(&[name])),
                DropPlan::ReadShortcut(PathBuf::from(name)),
                "{name}"
            );
        }
        // The address decides the type: the legacy IsYouTubeAll gives YouTube, any other http or https address Url.
        assert_eq!(
            address_kind("https://www.youtube.com/watch?v=aaaaaaaaaaa"),
            WallpaperType::YouTube
        );
        assert_eq!(
            address_kind("https://www.youtube.com/playlist?list=PLaaaaaaaaaaaa"),
            WallpaperType::YouTube
        );
        assert_eq!(address_kind("https://example.com/page"), WallpaperType::Url);
        assert_eq!(address_kind("https://youtu.be/aaaaaaaaaaa"), WallpaperType::Url);

        // The file is read with a cap, and only an http or https address comes out of it.
        let scratch = Scratch::new();
        let good = scratch.file("good.url", b"[InternetShortcut]\r\nURL=https://example.com/a\r\n");
        assert_eq!(read_shortcut(&good).as_deref(), Some("https://example.com/a"));
        let other = scratch.file(
            "other.url",
            b"[InternetShortcut]\r\nURL=file:///C:/Windows/notepad.exe\r\n",
        );
        assert_eq!(read_shortcut(&other), None);
        assert_eq!(read_shortcut(&scratch.root.join("missing.url")), None);
        // An address past the cap is never read.
        let mut big = vec![b'#'; usize::try_from(SHORTCUT_READ_LIMIT).expect("a small limit")];
        big.extend_from_slice(b"\r\nURL=https://example.com/late\r\n");
        let big = scratch.file("big.url", &big);
        assert_eq!(read_shortcut(&big), None);
    }

    /// An address is checked before any extension rule: it is never read as a file whatever its ending is.
    #[test]
    fn drop_address_entry_is_never_read_as_a_file() {
        for (address, kind) in [
            ("https://x.example/a.url", WallpaperType::Url),
            ("https://x.example/clip.mp4", WallpaperType::Url),
            ("https://x.example/theme.zip", WallpaperType::Url),
            ("HTTPS://X.example/a.gif", WallpaperType::Url),
            ("https://www.youtube.com/watch?v=aaaaaaaaaaa", WallpaperType::YouTube),
        ] {
            assert_eq!(
                classify(&paths(&[address])),
                DropPlan::CreateAddress {
                    kind,
                    address: address.to_owned()
                },
                "{address}"
            );
        }
        // A real path is still a path.
        assert!(matches!(
            classify(&paths(&["C:/Drop/http.gif"])),
            DropPlan::CreateFile { .. }
        ));
    }

    #[test]
    fn drop_address_among_files_is_ignored() {
        for names in [
            &["https://example.com/a", "C:/Drop/a.gif"][..],
            &["C:/Drop/a.zip", "https://example.com/a"][..],
            &["https://example.com/a", "https://example.com/b"][..],
            // The legacy IsUrl needs a host with two labels: this one is no address, and it is never a file either.
            &["http://localhost/a"][..],
            &["https://example.com/a b"][..],
        ] {
            assert_eq!(classify(&paths(names)), DropPlan::Ignore, "{names:?}");
        }
    }

    #[test]
    fn drop_a_zip_several_files_or_an_unknown_file_imports_in_order() {
        for names in [
            &["C:/Drop/a.zip"][..],
            &["C:/Drop/a.ZIP"][..],
            &["C:/Drop/b.zip", "C:/Drop/a.zip"][..],
            // Two files that would each create are not one file.
            &["C:/Drop/a.gif", "C:/Drop/b.mp4"][..],
            &["C:/Drop/a.gif", "C:/Drop/Link.url"][..],
            &["C:/Drop/notes.txt"][..],
            &["C:/Drop/no-extension"][..],
            &["C:/Drop/a.7z"][..],
        ] {
            assert_eq!(classify(&paths(names)), DropPlan::Import(paths(names)), "{names:?}");
        }
        assert_eq!(classify(&[]), DropPlan::Import(Vec::new()));
    }

    /// A per-process scratch folder that is removed when it is dropped.
    struct Scratch {
        root: PathBuf,
    }

    impl Scratch {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let root = std::env::temp_dir().join(format!(
                "sucrose-portal-drop-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&root).expect("a scratch folder");
            Self { root }
        }

        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.root.join(name);
            std::fs::write(&path, bytes).expect("a scratch file");
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.root).ok();
        }
    }
}
