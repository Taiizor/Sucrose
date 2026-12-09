//! The Theme Review dialog (THEM-03, UI-SPEC "Review Theme and Delete Theme", legacy `ThemeReview`): opened from the Review Theme item of
//! a library card's menu. It shows what the theme's own files say: the thumbnail, the title, the description and the type, then
//! the author, the contact, the version, the size, the tags and the two dates.
//!
//! The size is measured on a background thread (`library::folder_size`, which follows no links): a Skeleton line stands where it
//! goes until the number is there, and an em dash stands for a folder that cannot be measured. The contact is a link only when
//! it is an e-mail address (opened as `mailto:`) or an http or https address the legacy `IsUrl` accepts; any other text is
//! shown as plain text and never opened (T-05-80). Everything here only reads.
//!
//! The Theme Sharing dialog (THEM-05, UI-SPEC "Theme dialogs", legacy `ThemeShare`): [`open_share`] shows the Review header (a 96 x 60
//! thumbnail, the title and the description, one line each) and the Export Theme section. Export Theme asks the native save dialog
//! for a path (it starts in the Desktop folder, with the name `<title>.zip`) and hands the chosen path to the library, which asks the
//! service to write the archive; a theme that carries `SucrosePremium.json` shows the legacy Export Warning instead and asks for
//! nothing. The dialog writes no file itself. The Publish in Store section joins with the plan that backs it.
//!
//! The Delete Theme confirmation (THEM-03, D-27) is the same body with the consequence paragraph above the thumbnail row: [`open_delete`]
//! opens it with Keep Theme (which holds the focus) and Move to the bin (destructive); while the theme plays the second button
//! is disabled and the playing note stands under the paragraph. The dialog sends nothing itself: the confirm button runs the
//! handler it was given.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::SystemTime,
};

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    skeleton::Skeleton,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::{
    author::{PREMIUM_FILE, file_name_for},
    guard::{KnownFolder, KnownFolders},
    library::{self, LibraryTheme},
    theme::WallpaperType,
};

use super::{ABOUT_WIDTH, DIALOG_WIDTH, body, close_footer, footer, open_link, report::is_mail};
use crate::{
    i18n::{tr, tr_with},
    library::bin_name,
    settings::wallpaper::type_label_key,
    theme::{self, Mirror as _, own_direction, own_direction_tooltip},
};

/// The width of the label column (UI-SPEC).
const LABEL_WIDTH: f32 = 160.0;
/// The thumbnail (UI-SPEC: 192 x 120, 8 px radius).
const THUMB_SIZE: (f32, f32) = (192.0, 120.0);
/// The most lines of the title and of the description before the description scrolls.
const TITLE_LINES: usize = 2;
const DESCRIPTION_LINES: f32 = 4.0;
/// The most tag pills the dialog draws; the rest collapse into one "+N" pill.
const MAX_TAGS: usize = 5;
/// What stands where a value is missing: a size that could not be measured, an author the theme leaves empty.
const DASH: &str = "\u{2014}";

/// What the dialog shows of a theme, taken from the library scan so the dialog reads no file itself but the folder's size.
#[derive(Debug, Clone, PartialEq)]
pub struct ReviewData {
    /// The theme folder, inside the library.
    pub dir: PathBuf,
    /// The title as the card shows it.
    pub title: String,
    /// The description, when the theme has one.
    pub description: Option<String>,
    /// The wallpaper type.
    pub kind: WallpaperType,
    /// The author as the theme names itself.
    pub author: String,
    /// The contact text of the theme.
    pub contact: String,
    /// "<Version> (<AppVersion>)" of the theme.
    pub version: String,
    /// The tags of the theme.
    pub tags: Vec<String>,
    /// The creation time of the folder.
    pub created: Option<SystemTime>,
    /// The last write of `SucroseInfo.json`.
    pub modified: Option<SystemTime>,
}

impl ReviewData {
    /// The data of `theme`, its texts in the language of the Portal (`language` is a locale code).
    pub fn from_theme(theme: &LibraryTheme, language: &str) -> Self {
        let info = &theme.info;
        Self {
            dir: theme.dir.clone(),
            title: library::display_title(info, &theme.folder, language).to_owned(),
            description: library::display_description(info, language)
                .filter(|text| !text.trim().is_empty())
                .map(str::to_owned),
            kind: info.kind,
            author: info.author.clone(),
            contact: info.contact.clone(),
            version: format!("{} ({})", info.version, info.app_version),
            tags: info.tags.clone().unwrap_or_default(),
            created: theme.created,
            modified: theme.modified,
        }
    }
}

/// What the Size row shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// The folder is being measured on a background thread.
    Measuring,
    /// The folder has this many bytes.
    Known(u64),
    /// The folder could not be measured.
    Unknown,
}

/// The size as text: one decimal and the unit (B, KB, MB, GB, TB; 1024 steps), as the legacy size line.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    // Converting to f64 loses nothing that shows in one decimal.
    #[allow(clippy::cast_precision_loss, reason = "the value is shown with one decimal")]
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// What a click on the contact opens: `mailto:` and the address for an e-mail address, the address itself for an http or https
/// address the legacy `IsUrl` accepts, and nothing for any other text (T-05-80).
pub fn contact_target(contact: &str) -> Option<String> {
    if is_mail(contact) {
        Some(format!("mailto:{contact}"))
    } else if library::is_url(contact) {
        Some(contact.to_owned())
    } else {
        None
    }
}

/// The tags to draw: the non-blank ones, trimmed, at most [`MAX_TAGS`], and how many more there are.
fn tags_shown(tags: &[String]) -> (Vec<&str>, usize) {
    let all: Vec<&str> = tags
        .iter()
        .map(|tag| tag.trim())
        .filter(|tag| !tag.is_empty())
        .collect();
    let more = all.len().saturating_sub(MAX_TAGS);
    (all.into_iter().take(MAX_TAGS).collect(), more)
}

/// The dialog's body: one theme, its fields and the measured size.
pub struct ReviewView {
    data: ReviewData,
    thumbnail: Option<Arc<RenderImage>>,
    size: Size,
    /// The Delete Theme dialog's paragraph above the thumbnail row; `None` in the Review dialog.
    consequence: Option<SharedString>,
    /// Whether the theme plays now (Delete Theme dialog only): the confirm button is disabled and the note is shown.
    playing: bool,
    _measure: Task<()>,
}

impl ReviewView {
    fn new(
        data: ReviewData,
        thumbnail: Option<Arc<RenderImage>>,
        consequence: Option<SharedString>,
        playing: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let dir = data.dir.clone();
        // Walking a folder is disk work: it never runs on the UI thread.
        let measure = cx
            .background_executor()
            .spawn(async move { library::folder_size(&dir) });
        let task = cx.spawn(async move |this, cx| {
            let result = measure.await;
            this.update(cx, |this, cx| {
                this.size = match result {
                    Ok(bytes) => Size::Known(bytes),
                    Err(error) => {
                        // The path stays out of the log (T-03-63).
                        tracing::debug!(%error, "the size of a theme could not be measured");
                        Size::Unknown
                    }
                };
                cx.notify();
            })
            .ok();
        });
        Self {
            data,
            thumbnail,
            size: Size::Measuring,
            consequence,
            playing,
            _measure: task,
        }
    }

    /// Whether the theme of the Delete Theme dialog plays now.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// The service reported what plays: the confirm button of the Delete Theme dialog follows it.
    pub fn set_playing(&mut self, playing: bool, cx: &mut Context<Self>) {
        if self.playing != playing {
            self.playing = playing;
            cx.notify();
        }
    }

    /// What the Size row shows now.
    #[cfg(test)]
    pub fn size(&self) -> Size {
        self.size
    }

    /// A row of the details: the label at the start edge in a 160 px column, then the value.
    fn row(name: &'static str, label: SharedString, value: impl IntoElement, muted: Hsla) -> AnyElement {
        theme::row()
            .debug_selector(move || format!("review-row-{name}"))
            .w_full()
            .gap_3()
            .items_start()
            .child(
                div()
                    .debug_selector(move || format!("review-label-{name}"))
                    .w(px(LABEL_WIDTH))
                    .flex_none()
                    .text_xs()
                    .text_color(muted)
                    .text_start()
                    .child(label),
            )
            .child(
                div()
                    .debug_selector(move || format!("review-value-{name}"))
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .text_start()
                    .child(value),
            )
            .into_any_element()
    }

    /// A time as text, or the legacy Unknown.
    fn time_text(time: Option<SystemTime>) -> SharedString {
        let text = time.and_then(sucrose_platform::local_date_time);
        own_direction(&text.unwrap_or_else(|| tr("Portal.ThemeReview.ThemeCreateDate").to_string()))
    }
}

impl Render for ReviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (muted, secondary, primary) = {
            let colors = cx.theme();
            (colors.muted_foreground, colors.secondary, colors.primary)
        };
        let data = &self.data;
        let thumbnail = {
            let frame = div()
                .debug_selector(|| "review-thumbnail".to_string())
                .flex_none()
                .w(px(THUMB_SIZE.0))
                .h(px(THUMB_SIZE.1))
                .rounded(px(8.))
                .overflow_hidden()
                .bg(secondary);
            match &self.thumbnail {
                Some(image) => frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover)),
                None => frame,
            }
        };
        let title = SharedString::from(data.title.clone());
        let heading = div()
            .id("review-title")
            .debug_selector(|| "review-title".to_string())
            .w_full()
            .text_size(px(16.))
            .line_height(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .line_clamp(TITLE_LINES)
            .text_start()
            .child(own_direction(&title))
            .tooltip(own_direction_tooltip(&title));
        let description = data.description.as_ref().map(|text| {
            div()
                .id("review-description")
                .debug_selector(|| "review-description".to_string())
                .w_full()
                .max_h(px(DESCRIPTION_LINES * 20.))
                .overflow_y_scroll()
                .text_sm()
                .line_height(px(20.))
                .text_start()
                .child(own_direction(text))
        });
        let chip = div()
            .debug_selector(|| "review-type".to_string())
            .h(px(24.))
            .px_2()
            .flex()
            .items_center()
            .rounded_full()
            .bg(secondary)
            .text_xs()
            .child(tr(type_label_key(data.kind)));
        let header = theme::row().w_full().gap_4().items_start().child(thumbnail).child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_2()
                .child(heading)
                .children(description)
                .child(div().flex().child(chip)),
        );

        let author = if data.author.trim().is_empty() {
            SharedString::from(DASH)
        } else {
            own_direction(&data.author)
        };
        let contact = (!data.contact.trim().is_empty()).then(|| {
            let text = own_direction(&data.contact);
            match contact_target(&data.contact) {
                Some(target) => div()
                    .debug_selector(|| "review-contact-link".to_string())
                    .child(
                        Button::new("review-contact")
                            .link()
                            .small()
                            .label(text)
                            .text_color(primary)
                            .on_click(move |_, _, cx| open_link(&target, cx)),
                    )
                    .into_any_element(),
                None => div()
                    .debug_selector(|| "review-contact-text".to_string())
                    .child(text)
                    .into_any_element(),
            }
        });
        let size = match self.size {
            Size::Measuring => div()
                .debug_selector(|| "review-size-skeleton".to_string())
                .child(Skeleton::new().h(px(16.)).w(px(96.)))
                .into_any_element(),
            Size::Known(bytes) => own_direction(&size_text(bytes)).into_any_element(),
            Size::Unknown => div()
                .debug_selector(|| "review-size-unknown".to_string())
                .child(DASH)
                .into_any_element(),
        };
        let (shown, more) = tags_shown(&data.tags);
        let tags = if shown.is_empty() {
            div()
                .debug_selector(|| "review-tags-none".to_string())
                .child(tr("Portal.ThemeReview.ThemeTagsText"))
                .into_any_element()
        } else {
            let pill = |text: SharedString| {
                div()
                    .h(px(24.))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(secondary)
                    .text_xs()
                    .child(text)
            };
            theme::row()
                .debug_selector(|| "review-tags".to_string())
                .flex_wrap()
                .gap_1()
                .children(shown.into_iter().map(|tag| pill(own_direction(tag))))
                .when(more > 0, |row| row.child(pill(SharedString::from(format!("+{more}")))))
                .into_any_element()
        };
        let consequence = self.consequence.as_ref().map(|text| {
            div()
                .debug_selector(|| "delete-consequence".to_string())
                .w_full()
                .text_sm()
                .text_start()
                .child(text.clone())
                .into_any_element()
        });
        let playing_note = (self.consequence.is_some() && self.playing).then(|| {
            div()
                .debug_selector(|| "delete-playing-note".to_string())
                .w_full()
                .text_xs()
                .text_start()
                .text_color(muted)
                .child(tr("Portal.ThemeDelete.Playing"))
                .into_any_element()
        });
        let rows = consequence
            .into_iter()
            .chain(playing_note)
            .chain([
                header.into_any_element(),
                Self::row("author", tr("Portal.ThemeReview.ThemeAuthor"), author, muted),
            ])
            .chain(contact.map(|contact| Self::row("contact", tr("Portal.ThemeReview.ThemeContact"), contact, muted)))
            .chain([
                Self::row(
                    "version",
                    tr("Portal.ThemeReview.ThemeVersion"),
                    own_direction(&data.version),
                    muted,
                ),
                Self::row("size", tr("Portal.ThemeReview.ThemeSize"), size, muted),
                Self::row("tags", tr("Portal.ThemeReview.ThemeTags"), tags, muted),
                Self::row(
                    "created",
                    tr("Portal.ThemeReview.ThemeCreate"),
                    Self::time_text(data.created),
                    muted,
                ),
                Self::row(
                    "modified",
                    tr("Portal.ThemeReview.ThemeModify"),
                    Self::time_text(data.modified),
                    muted,
                ),
            ])
            .collect::<Vec<_>>();
        body(window, rows)
    }
}

/// Opens the Theme Review dialog of `data`; `thumbnail` is the decoded cover the library already holds, when it still does. The
/// returned view is the dialog's body.
pub fn open_review(
    data: ReviewData,
    thumbnail: Option<Arc<RenderImage>>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ReviewView> {
    let close_focus = cx.focus_handle();
    open_review_focusing(data, thumbnail, close_focus, window, cx)
}

/// [`open_review`] with the focus handle of the Close button given, so a test can ask whether it holds the focus.
fn open_review_focusing(
    data: ReviewData,
    thumbnail: Option<Arc<RenderImage>>,
    close_focus: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ReviewView> {
    let view = cx.new(|cx| ReviewView::new(data, thumbnail, None, false, cx));
    let shown = view.clone();
    // The builder runs for every frame the dialog is shown; the focus moves once, on the first.
    let focus_pending = Rc::new(Cell::new(true));
    window.open_dialog(cx, move |dialog, window, _cx| {
        if focus_pending.replace(false) {
            let close_focus = close_focus.clone();
            window.on_next_frame(move |window, cx| window.focus(&close_focus, cx));
        }
        dialog
            .title(tr("Portal.ThemeReview.Title"))
            .w(px(ABOUT_WIDTH))
            .child(view.clone())
            .footer(
                footer().child(
                    Button::new("dialog-close")
                        .debug_selector(|| "review-close".to_string())
                        .primary()
                        .label(tr("Portal.ThemeReview.Close"))
                        .track_focus(&close_focus)
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
    shown
}

/// What runs when Move to the bin is pressed.
type ConfirmHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The consequence paragraph of the Delete Theme dialog (D-27): what moves where, what can be restored and what is deleted for good.
pub fn consequence_text(title: &str, bin: &str) -> SharedString {
    tr_with("Portal.ThemeDelete.Body", &[("title", title), ("bin", bin)])
}

/// Opens the Delete Theme confirmation of `data`: the Review body under the consequence paragraph, Keep Theme (focused) and the
/// destructive Move to the bin. `playing` disables the second button while the theme plays. `on_confirm` runs when it is pressed,
/// after the dialog closed; Keep Theme and Escape close the dialog and run nothing. The returned view is the dialog's body: the
/// library tells it when the theme starts or stops playing.
pub fn open_delete(
    data: ReviewData,
    thumbnail: Option<Arc<RenderImage>>,
    playing: bool,
    on_confirm: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ReviewView> {
    let keep_focus = cx.focus_handle();
    open_delete_focusing(data, thumbnail, playing, Rc::new(on_confirm), keep_focus, window, cx)
}

/// [`open_delete`] with the focus handle of Keep Theme given, so a test can ask whether it holds the focus.
fn open_delete_focusing(
    data: ReviewData,
    thumbnail: Option<Arc<RenderImage>>,
    playing: bool,
    on_confirm: ConfirmHandler,
    keep_focus: FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ReviewView> {
    let consequence = consequence_text(&data.title, &bin_name());
    let view = cx.new(|cx| ReviewView::new(data, thumbnail, Some(consequence), playing, cx));
    let shown = view.clone();
    let focus_pending = Rc::new(Cell::new(true));
    window.open_dialog(cx, move |dialog, window, cx| {
        if focus_pending.replace(false) {
            let keep_focus = keep_focus.clone();
            window.on_next_frame(move |window, cx| window.focus(&keep_focus, cx));
        }
        let playing = view.read(cx).playing();
        let on_confirm = Rc::clone(&on_confirm);
        dialog
            .title(tr("Portal.ThemeDelete.Title"))
            .w(px(ABOUT_WIDTH))
            .child(view.clone())
            .footer(
                footer()
                    .child(
                        Button::new("delete-keep")
                            .debug_selector(|| "delete-keep".to_string())
                            .label(tr("Portal.ThemeDelete.Keep"))
                            .track_focus(&keep_focus)
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("delete-confirm")
                            .debug_selector(|| "delete-confirm".to_string())
                            .danger()
                            .label(tr_with("Portal.ThemeDelete.Delete", &[("bin", &bin_name())]))
                            .disabled(playing)
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                on_confirm(window, cx);
                            }),
                    ),
            )
    });
    shown
}

/// The thumbnail of the Theme Sharing header (UI-SPEC: 96 x 60, 8 px radius).
const SHARE_THUMB: (f32, f32) = (96.0, 60.0);

/// What runs when the person chose where the archive goes: it gets the absolute path.
type ExportHandler = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// The name the save dialog offers: the title without the characters a file name cannot hold, and `.zip` (legacy `Clean.FileName`).
pub fn export_file_name(title: &str) -> String {
    format!("{}.zip", file_name_for(title))
}

/// The folder the save dialog starts in: the Desktop, as the legacy export did. An OS that lists no Desktop folder (until its
/// phase) gives an empty path, which leaves the choice to the OS dialog.
pub fn export_start_folder(known: &KnownFolders) -> PathBuf {
    known
        .get(KnownFolder::Desktop)
        .next()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// The legacy Export Warning (a theme installed from the premium store is never exported): a title, the message and Close. The
/// Portal shows it before the save dialog, and when the service refuses a premium theme itself.
pub fn open_export_blocked(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, window, _cx| {
        dialog
            .title(tr("Portal.ThemeShare.ThemeExport.Premium.Title"))
            .w(px(DIALOG_WIDTH))
            .child(body(
                window,
                [div()
                    .debug_selector(|| "share-premium-warning".to_string())
                    .text_sm()
                    .text_start()
                    .child(tr("Portal.ThemeShare.ThemeExport.Premium.Message"))
                    .into_any_element()],
            ))
            .footer(close_footer(tr("Portal.ThemeShare.ThemeExport.Premium.Close")))
    });
}

/// The body of the Theme Sharing dialog: the theme's header and the Export Theme section.
pub struct ShareView {
    data: ReviewData,
    thumbnail: Option<Arc<RenderImage>>,
    on_export: ExportHandler,
    /// Whether the person is choosing a path (the check for the premium mark runs, or the save dialog is open).
    asking: bool,
    /// Whether the service has the request and has not answered yet.
    exporting: bool,
}

impl ShareView {
    /// Whether Export Theme is disabled: a path is being chosen or the service has not answered.
    fn busy(&self) -> bool {
        self.asking || self.exporting
    }

    /// The library tells the dialog that the service took the request (`true`) or answered it (`false`).
    pub fn set_exporting(&mut self, exporting: bool, cx: &mut Context<Self>) {
        if self.exporting != exporting {
            self.exporting = exporting;
            cx.notify();
        }
    }

    /// Whether the dialog waits for the service's answer.
    #[cfg(test)]
    pub fn exporting(&self) -> bool {
        self.exporting
    }

    /// Export Theme was pressed: a premium theme shows the warning; any other asks the OS for a path and hands it to the library.
    /// The mark is looked for off the UI thread.
    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.asking = true;
        cx.notify();
        let dir = self.data.dir.clone();
        let premium = cx
            .background_executor()
            .spawn(async move { dir.join(PREMIUM_FILE).exists() });
        let name = export_file_name(&self.data.title);
        let on_export = Rc::clone(&self.on_export);
        let this = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let blocked = premium.await;
                let chosen = if blocked {
                    None
                } else {
                    let picked = cx
                        .update(|_, cx| {
                            let start = export_start_folder(&sucrose_platform::current().known_folders());
                            cx.prompt_for_new_path(&start, Some(&name))
                        })
                        .ok();
                    match picked {
                        Some(picked) => picked.await.ok().and_then(Result::ok).flatten(),
                        None => None,
                    }
                };
                cx.update(|window, cx| {
                    this.update(cx, |this, cx| {
                        this.asking = false;
                        cx.notify();
                    })
                    .ok();
                    if blocked {
                        open_export_blocked(window, cx);
                    } else if let Some(path) = chosen {
                        match path.into_os_string().into_string() {
                            Ok(text) => on_export(text, window, cx),
                            Err(_) => tracing::info!("the chosen export path is not text, nothing was exported"),
                        }
                    }
                })
                .ok();
            })
            .detach();
    }
}

impl Render for ShareView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (muted, secondary) = {
            let colors = cx.theme();
            (colors.muted_foreground, colors.secondary)
        };
        let data = &self.data;
        let thumbnail = {
            let frame = div()
                .debug_selector(|| "share-thumbnail".to_string())
                .flex_none()
                .w(px(SHARE_THUMB.0))
                .h(px(SHARE_THUMB.1))
                .rounded(px(8.))
                .overflow_hidden()
                .bg(secondary);
            match &self.thumbnail {
                Some(image) => frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover)),
                None => frame,
            }
        };
        let title = SharedString::from(data.title.clone());
        let heading = div()
            .id("share-title")
            .debug_selector(|| "share-title".to_string())
            .w_full()
            .text_size(px(16.))
            .line_height(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .truncate()
            .text_start()
            .child(own_direction(&title))
            .tooltip(own_direction_tooltip(&title));
        let description = data.description.as_ref().map(|text| {
            div()
                .id("share-description")
                .debug_selector(|| "share-description".to_string())
                .w_full()
                .text_sm()
                .line_height(px(20.))
                .text_color(muted)
                .truncate()
                .text_start()
                .child(own_direction(text))
                .tooltip(own_direction_tooltip(text))
        });
        let header = theme::row()
            .w_full()
            .gap_4()
            .items_center()
            .child(thumbnail)
            .child(v_flex().flex_1().min_w_0().gap_1().child(heading).children(description));
        let export = v_flex()
            .debug_selector(|| "share-export-section".to_string())
            .w_full()
            .gap_3()
            .p_4()
            .rounded(px(8.))
            .bg(secondary)
            .child(
                div()
                    .debug_selector(|| "share-export-text".to_string())
                    .w_full()
                    .text_sm()
                    .text_start()
                    .child(tr("Portal.ThemeShare.ExportBody")),
            )
            .child(
                gpui_kit::base::LogicalStyledExt::justify_flex_end(theme::row().w_full()).child(
                    Button::new("share-export")
                        .debug_selector(|| "share-export".to_string())
                        .label(tr("Portal.ThemeShare.ThemeExport"))
                        .disabled(self.busy())
                        .on_click(cx.listener(|this, _, window, cx| this.export(window, cx))),
                ),
            );
        body(window, [header.into_any_element(), export.into_any_element()])
    }
}

/// Opens the Theme Sharing dialog of `data`; `thumbnail` is the decoded cover the library already holds, when it still does.
/// `on_export` runs with the absolute path the person chose in the save dialog. The returned view is the dialog's body: the library
/// tells it when the service took the request and when it answered.
pub fn open_share(
    data: ReviewData,
    thumbnail: Option<Arc<RenderImage>>,
    on_export: impl Fn(String, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ShareView> {
    let view = cx.new(|_| ShareView {
        data,
        thumbnail,
        on_export: Rc::new(on_export),
        asking: false,
        exporting: false,
    });
    let shown = view.clone();
    window.open_dialog(cx, move |dialog, _, _cx| {
        dialog
            .title(tr("Portal.ThemeShare.Title"))
            .w(px(ABOUT_WIDTH))
            .child(view.clone())
            .footer(close_footer(tr("Portal.ThemeShare.Close")))
    });
    shown
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, fs, path::PathBuf, rc::Rc, time::Duration};

    use gpui_kit::{
        AppContext as _, Bounds, Context, Entity, FocusHandle, Modifiers, Pixels, Render, TestAppContext,
        VisualTestContext, Window, base::Root, div, px, size,
    };
    use sucrose_core::{
        guard::{KnownFolder, KnownFolders},
        language::{Language, Source},
        library::{Compatibility, LibraryTheme},
        theme::{SucroseInfo, WallpaperType},
        version::LegacyVersion,
    };

    use super::{
        DASH, ReviewData, ReviewView, ShareView, Size, consequence_text, contact_target, export_file_name,
        export_start_folder, open_delete_focusing, open_review, open_review_focusing, open_share, size_text,
        tags_shown,
    };
    use crate::{i18n, library::bin_name, theme};

    /// A theme as the scan reads it.
    fn library_theme(dir: PathBuf, contact: &str, tags: Option<Vec<String>>) -> LibraryTheme {
        LibraryTheme {
            folder: "Rain".to_owned(),
            dir,
            info: SucroseInfo {
                app_version: LegacyVersion::new(26, 12, 3, 0),
                version: LegacyVersion::new(1, 0, 0, 1),
                title: "Rain at Night".to_owned(),
                thumbnail: String::new(),
                preview: String::new(),
                description: "Rain on the window.".to_owned(),
                author: "Someone".to_owned(),
                license: None,
                contact: contact.to_owned(),
                kind: WallpaperType::Web,
                source: String::new(),
                tags,
                arguments: None,
                localization: None,
                extra: Default::default(),
            },
            thumbnail: PathBuf::new(),
            preview: PathBuf::new(),
            compatibility: Compatibility::Compatible,
            created: None,
            modified: None,
            index: Vec::new(),
        }
    }

    /// A folder under the temp folder, removed again when it goes out of scope.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-review-{}-{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The window root of the tests: the dialog layer sits in the Root, the dialog is opened from outside.
    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
            div()
        }
    }

    /// A window in the language of `code` with the review of `data` open.
    fn review_window<'a>(
        cx: &'a mut TestAppContext,
        code: &str,
        data: ReviewData,
    ) -> (Entity<ReviewView>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| {
            i18n::apply_language(
                Language::from_code(code).expect("one of the 25 languages"),
                Source::Settings,
                cx,
            )
        });
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(900.), px(900.)));
        let view = window.update(|window, cx| open_review(data, None, window, cx));
        draw(window);
        (view, window)
    }

    /// One frame without letting the background work finish first: what a person sees while the size is measured.
    fn draw_now(window: &mut VisualTestContext) {
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    fn draw(window: &mut VisualTestContext) {
        window.executor().advance_clock(Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
        });
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    fn has(window: &mut VisualTestContext, name: &'static str) -> bool {
        window.debug_bounds(name).is_some()
    }

    fn bounds(window: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
        window
            .debug_bounds(name)
            .unwrap_or_else(|| panic!("the window has {name}"))
    }

    fn data_of(theme: &LibraryTheme) -> ReviewData {
        ReviewData::from_theme(theme, "en")
    }

    #[test]
    fn review_shows_the_theme_fields_with_the_legacy_defaults() {
        let scratch = Scratch::new("fields");
        let full = library_theme(
            scratch.0.clone(),
            "a@b.co",
            Some(vec!["rain".to_owned(), "night".to_owned()]),
        );
        let data = data_of(&full);
        assert_eq!(
            data.version, "1.0.0.1 (26.12.3.0)",
            "Version (AppVersion) as the legacy dialog"
        );
        assert_eq!(data.title, "Rain at Night");
        assert_eq!(data.description.as_deref(), Some("Rain on the window."));
        assert_eq!(data.tags, ["rain", "night"]);

        // A theme without a description omits the paragraph, and null or empty tags read None.
        let mut bare = library_theme(scratch.0.clone(), "", None);
        bare.info.description = String::new();
        let data = data_of(&bare);
        assert_eq!(data.description, None);
        assert!(data.tags.is_empty());
        let empty = data_of(&library_theme(scratch.0.clone(), "", Some(Vec::new())));
        assert!(empty.tags.is_empty());
        assert_eq!(tags_shown(&["  ".to_owned()]).0.len(), 0, "blank tags are not tags");
        // The date that cannot be read is Unknown.
        assert!(ReviewView::time_text(None).contains("Unknown"));
        assert!(
            ReviewView::time_text(Some(std::time::SystemTime::now()))
                .chars()
                .any(|c| c.is_ascii_digit())
        );
    }

    #[gpui_kit::test]
    fn review_dialog_draws_the_fields_in_the_legacy_layout(cx: &mut TestAppContext) {
        let scratch = Scratch::new("layout");
        let theme = library_theme(scratch.0.clone(), "a@b.co", Some(Vec::new()));
        let (_view, window) = review_window(cx, "EN", data_of(&theme));
        let thumbnail = bounds(window, "review-thumbnail");
        assert!((f32::from(thumbnail.size.width) - 192.).abs() < 0.5, "{thumbnail:?}");
        assert!((f32::from(thumbnail.size.height) - 120.).abs() < 0.5, "{thumbnail:?}");
        for name in ["review-title", "review-description", "review-type", "review-tags-none"] {
            assert!(has(window, name), "{name}");
        }
        for (label, value) in [
            ("review-label-author", "review-value-author"),
            ("review-label-contact", "review-value-contact"),
            ("review-label-version", "review-value-version"),
            ("review-label-size", "review-value-size"),
            ("review-label-tags", "review-value-tags"),
            ("review-label-created", "review-value-created"),
            ("review-label-modified", "review-value-modified"),
        ] {
            let label = bounds(window, label);
            assert!(
                (f32::from(label.size.width) - 160.).abs() < 0.5,
                "the label column is 160 px: {label:?}"
            );
            assert!(label.right() <= bounds(window, value).left(), "{value}");
        }
    }

    #[gpui_kit::test]
    fn review_close_has_the_focus(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let scratch = Scratch::new("close");
        let theme = library_theme(scratch.0.clone(), "", None);
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(900.), px(900.)));
        let close = window.update(|_, cx| cx.focus_handle());
        let (data, handle) = (data_of(&theme), close.clone());
        window.update(|window, cx| open_review_focusing(data, None, handle, window, cx));
        draw(window);
        assert!(has(window, "review-close"));
        assert!(window.update(|window, cx| window.has_active_dialog(cx)));
        assert!(
            window.update(|window, _| close.is_focused(window)),
            "Close has the focus"
        );
    }

    #[test]
    fn review_contact_is_a_link_only_for_mail_and_http() {
        assert_eq!(contact_target("a@b.co").as_deref(), Some("mailto:a@b.co"));
        assert_eq!(
            contact_target("https://x.example").as_deref(),
            Some("https://x.example")
        );
        assert_eq!(
            contact_target("HTTP://x.example/a?b=c").as_deref(),
            Some("HTTP://x.example/a?b=c")
        );
        for plain in [
            "javascript:alert(1)",
            "file:///C:/",
            "ftp://x.example",
            "x.example",
            "https://localhost",
            "a@b",
            "mailto:a@b.co",
            "https://x.example\u{a} calc",
            "",
        ] {
            assert_eq!(contact_target(plain), None, "{plain:?} is never opened");
        }
    }

    #[gpui_kit::test]
    fn review_contact_link_opens_the_address_and_plain_text_opens_nothing(cx: &mut TestAppContext) {
        let scratch = Scratch::new("contact");
        for (contact, opened) in [
            ("https://x.example", Some("https://x.example")),
            ("a@b.co", Some("mailto:a@b.co")),
        ] {
            let theme = library_theme(scratch.0.clone(), contact, None);
            let (_view, window) = review_window(cx, "EN", data_of(&theme));
            assert!(has(window, "review-contact-link"), "{contact}");
            let at = bounds(window, "review-contact-link").center();
            window.simulate_click(at, Modifiers::none());
            draw(window);
            assert_eq!(cx.opened_url().as_deref(), opened, "{contact}");
        }
        let theme = library_theme(scratch.0.clone(), "javascript:alert(1)", None);
        let (_view, window) = review_window(cx, "EN", data_of(&theme));
        assert!(!has(window, "review-contact-link"));
        assert!(has(window, "review-contact-text"), "shown as plain text");
    }

    #[gpui_kit::test]
    fn review_size_is_measured_off_the_ui_thread(cx: &mut TestAppContext) {
        let scratch = Scratch::new("size");
        fs::write(scratch.0.join("a.bin"), vec![0_u8; 1536]).expect("a file");
        fs::create_dir_all(scratch.0.join("deep")).expect("a folder");
        fs::write(scratch.0.join("deep/b.bin"), vec![0_u8; 512]).expect("a file");
        let theme = library_theme(scratch.0.clone(), "", None);
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(900.), px(900.)));
        let data = data_of(&theme);
        let view = window.update(|window, cx| open_review(data, None, window, cx));
        // The dialog is on screen before the background thread has said anything: a Skeleton line stands for the size.
        draw_now(window);
        assert_eq!(view.read_with(window, |view, _| view.size()), Size::Measuring);
        assert!(has(window, "review-size-skeleton"));
        assert!(!has(window, "review-size-unknown"));

        draw(window);
        assert_eq!(view.read_with(window, |view, _| view.size()), Size::Known(2048));
        assert!(!has(window, "review-size-skeleton"), "the number replaced the skeleton");
        assert_eq!(size_text(2048), "2.0 KB");
    }

    #[gpui_kit::test]
    fn review_size_of_a_folder_that_cannot_be_measured_is_a_dash(cx: &mut TestAppContext) {
        let scratch = Scratch::new("nosize");
        let theme = library_theme(scratch.0.join("gone"), "", None);
        let (view, window) = review_window(cx, "EN", data_of(&theme));
        assert_eq!(view.read_with(window, |view, _| view.size()), Size::Unknown);
        assert!(has(window, "review-size-unknown"));
        assert_eq!(DASH, "\u{2014}");
    }

    #[test]
    fn review_sizes_read_like_the_legacy_line() {
        assert_eq!(size_text(0), "0 B");
        assert_eq!(size_text(1023), "1023 B");
        assert_eq!(size_text(1024), "1.0 KB");
        assert_eq!(size_text(1_572_864), "1.5 MB");
        assert_eq!(size_text(5 * 1024 * 1024 * 1024), "5.0 GB");
        assert_eq!(size_text(u64::MAX), "16777216.0 TB");
    }

    #[test]
    fn review_shows_at_most_five_tags_and_counts_the_rest() {
        let tags: Vec<String> = (1..=8).map(|n| format!("t{n}")).collect();
        let (shown, more) = tags_shown(&tags);
        assert_eq!(shown, ["t1", "t2", "t3", "t4", "t5"]);
        assert_eq!(more, 3);
        assert_eq!(tags_shown(&tags[..1]), (vec!["t1"], 0));
    }

    /// The bounds of the parts that stand at the start edge, in the language of `code`.
    fn edges(cx: &mut TestAppContext, code: &str) -> [Bounds<Pixels>; 4] {
        let scratch = Scratch::new("rtl");
        let theme = library_theme(scratch.0.clone(), "", None);
        let (_view, window) = review_window(cx, code, data_of(&theme));
        [
            bounds(window, "review-thumbnail"),
            bounds(window, "review-title"),
            bounds(window, "review-label-author"),
            bounds(window, "review-value-author"),
        ]
    }

    #[gpui_kit::test]
    fn rtl_review_puts_the_thumbnail_and_labels_at_the_start_edge(cx: &mut TestAppContext) {
        let [thumbnail, title, label, value] = edges(cx, "EN");
        assert!(
            thumbnail.right() <= title.left(),
            "English: the thumbnail, then the title"
        );
        assert!(label.right() <= value.left(), "English: the label, then the value");
        assert!(label.left() < value.left());
        for code in ["AR", "HE"] {
            let [thumbnail, title, label, value] = edges(cx, code);
            assert!(
                title.right() <= thumbnail.left(),
                "{code}: the thumbnail at the start (right) edge"
            );
            assert!(
                value.right() <= label.left(),
                "{code}: the label column at the start (right) edge"
            );
        }
    }

    #[test]
    fn review_and_library_menu_every_text_resolves() {
        // Every key the dialog and the menu pass to `tr(...)`, read from their sources, has an English text; so has every
        // wallpaper type name the chip can show.
        let mut keys: Vec<String> = Vec::new();
        for source in [include_str!("review.rs"), include_str!("../library/menu.rs")] {
            let production = source
                .split("\n#[cfg(test)]\nmod tests")
                .next()
                .expect("the production part");
            for part in production.split("tr(\"").skip(1) {
                if let Some(key) = part.split('"').next()
                    && key.starts_with("Portal.")
                {
                    keys.push(key.to_owned());
                }
            }
        }
        for kind in [
            WallpaperType::Gif,
            WallpaperType::Url,
            WallpaperType::Web,
            WallpaperType::Video,
            WallpaperType::YouTube,
            WallpaperType::Application,
        ] {
            keys.push(crate::settings::wallpaper::type_label_key(kind).to_owned());
        }
        for reason in ["Portal.Connection.Unavailable", "Portal.LibraryCard.Selected"] {
            keys.push(reason.to_owned());
        }
        assert!(keys.len() >= 20, "the scan found the keys: {keys:?}");
        for key in keys {
            assert_ne!(rust_i18n::t!(&key, locale = "en"), key, "{key} has no English text");
        }
    }

    /// A window in the language of `code` with the Delete Theme dialog of `data` open: the view, how often Move to the bin ran, the
    /// focus handle of Keep Theme, and a function that opens the dialog again after it closed.
    struct DeleteRig {
        view: Entity<ReviewView>,
        confirmed: Rc<Cell<u32>>,
        keep: FocusHandle,
    }

    fn open_again(
        window: &mut VisualTestContext,
        data: &ReviewData,
        playing: bool,
        confirmed: &Rc<Cell<u32>>,
        keep: &FocusHandle,
    ) -> Entity<ReviewView> {
        let (data, counter, keep) = (data.clone(), Rc::clone(confirmed), keep.clone());
        let view = window.update(|window, cx| {
            open_delete_focusing(
                data,
                None,
                playing,
                Rc::new(move |_, _| counter.set(counter.get() + 1)),
                keep,
                window,
                cx,
            )
        });
        draw(window);
        view
    }

    fn delete_window<'a>(
        cx: &'a mut TestAppContext,
        code: &str,
        data: &ReviewData,
        playing: bool,
    ) -> (DeleteRig, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| {
            i18n::apply_language(
                Language::from_code(code).expect("one of the 25 languages"),
                Source::Settings,
                cx,
            )
        });
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(900.), px(900.)));
        let keep = window.update(|_, cx| cx.focus_handle());
        let confirmed = Rc::new(Cell::new(0));
        let view = open_again(window, data, playing, &confirmed, &keep);
        (DeleteRig { view, confirmed, keep }, window)
    }

    fn dialog_open(window: &mut VisualTestContext) -> bool {
        use gpui_kit::component::WindowExt as _;
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    fn click_named(window: &mut VisualTestContext, name: &'static str) {
        let at = bounds(window, name).center();
        window.simulate_click(at, Modifiers::none());
        draw(window);
    }

    #[gpui_kit::test]
    fn delete_dialog_focuses_keep_theme_and_sends_only_on_move(cx: &mut TestAppContext) {
        let scratch = Scratch::new("delete");
        let theme = library_theme(scratch.0.clone(), "", None);
        let data = data_of(&theme);
        let (rig, window) = delete_window(cx, "EN", &data, false);
        assert!(dialog_open(window), "the confirmation is open");
        assert!(
            has(window, "delete-consequence"),
            "the consequence paragraph is above the details"
        );
        assert!(
            bounds(window, "delete-consequence").bottom() <= bounds(window, "review-thumbnail").top(),
            "the paragraph sits above the thumbnail row"
        );
        assert!(
            has(window, "review-row-author"),
            "the Review body follows the paragraph"
        );
        assert!(
            !has(window, "delete-playing-note"),
            "no playing note while the theme does not play"
        );
        assert!(
            window.update(|window, _| rig.keep.is_focused(window)),
            "Keep Theme has the focus"
        );
        assert_eq!(
            consequence_text("Rain at Night", "Recycle Bin"),
            "Move Rain at Night to the Recycle Bin? You can restore the theme from the Recycle Bin. \
             Your customizations for this theme (Properties) are deleted for good."
        );

        // Escape closes it and sends nothing.
        window.simulate_keystrokes("escape");
        draw(window);
        assert!(!dialog_open(window), "Escape closed the dialog");
        assert_eq!(rig.confirmed.get(), 0, "Escape moved nothing");

        // Enter on the focused Keep Theme closes it and sends nothing.
        open_again(window, &data, false, &rig.confirmed, &rig.keep);
        window.simulate_keystrokes("enter");
        draw(window);
        assert!(!dialog_open(window), "Enter on Keep Theme closed the dialog");
        assert_eq!(rig.confirmed.get(), 0, "Enter never confirms by accident");

        // A click on Keep Theme closes it and sends nothing.
        open_again(window, &data, false, &rig.confirmed, &rig.keep);
        click_named(window, "delete-keep");
        assert!(!dialog_open(window));
        assert_eq!(rig.confirmed.get(), 0, "Keep Theme moved nothing");

        // Move to the bin runs once and closes the dialog.
        open_again(window, &data, false, &rig.confirmed, &rig.keep);
        click_named(window, "delete-confirm");
        assert!(!dialog_open(window), "Move to the bin closed the dialog");
        assert_eq!(rig.confirmed.get(), 1, "Move to the bin ran once");
        drop(rig.view);
    }

    #[gpui_kit::test]
    fn delete_confirm_is_disabled_with_the_playing_note_while_the_theme_plays(cx: &mut TestAppContext) {
        let scratch = Scratch::new("delete-playing");
        let theme = library_theme(scratch.0.clone(), "", None);
        let (rig, window) = delete_window(cx, "EN", &data_of(&theme), true);
        assert!(
            has(window, "delete-playing-note"),
            "the playing note stands under the paragraph"
        );

        click_named(window, "delete-confirm");
        assert!(dialog_open(window), "a disabled Move to the bin keeps the dialog open");
        assert_eq!(rig.confirmed.get(), 0, "and sends nothing");

        // The theme stops playing while the dialog is open: the button works and the note goes.
        rig.view.update(window, |view, cx| view.set_playing(false, cx));
        draw(window);
        assert!(!has(window, "delete-playing-note"));
        click_named(window, "delete-confirm");
        assert_eq!(rig.confirmed.get(), 1);
    }

    #[gpui_kit::test]
    fn rtl_delete_dialog_mirrors_and_keeps_the_footer(cx: &mut TestAppContext) {
        for code in ["EN", "AR", "HE"] {
            let scratch = Scratch::new("delete-rtl");
            let theme = library_theme(scratch.0.clone(), "", None);
            let (_rig, window) = delete_window(cx, code, &data_of(&theme), false);
            let (keep, confirm) = (bounds(window, "delete-keep"), bounds(window, "delete-confirm"));
            // The destructive action is the last of the footer and stands at the right edge in every language (dialogs::footer).
            assert!(
                confirm.right() > keep.right(),
                "{code}: Move to the bin is rightmost: {keep:?} {confirm:?}"
            );
            let (paragraph, thumbnail, title) = (
                bounds(window, "delete-consequence"),
                bounds(window, "review-thumbnail"),
                bounds(window, "review-title"),
            );
            assert!(
                paragraph.bottom() <= thumbnail.top(),
                "{code}: the paragraph is above the thumbnail row"
            );
            if code == "EN" {
                assert!(thumbnail.right() <= title.left(), "English: the thumbnail at the left");
            } else {
                assert!(
                    title.right() <= thumbnail.left(),
                    "{code}: the thumbnail at the start (right) edge"
                );
                assert!(
                    (f32::from(paragraph.right()) - f32::from(thumbnail.right())).abs() < 0.5,
                    "{code}: the paragraph starts at the same (right) edge as the thumbnail: {paragraph:?} {thumbnail:?}"
                );
            }
        }
    }

    #[test]
    fn delete_every_text_resolves() {
        // Every key the Delete Theme dialog, its menu item and its toasts pass to `tr(...)` or `tr_with(...)`, read from their sources,
        // has an English text in the language files, and the bin has a name for this OS.
        let mut keys: Vec<String> = Vec::new();
        for source in [
            include_str!("review.rs"),
            include_str!("../library/menu.rs"),
            include_str!("../library/mod.rs"),
        ] {
            let production = source
                .split("\n#[cfg(test)]\nmod tests")
                .next()
                .expect("the production part");
            for opener in ["tr(\"", "tr_with(\""] {
                for part in production.split(opener).skip(1) {
                    if let Some(key) = part.split('"').next()
                        && (key.starts_with("Portal.ThemeDelete.")
                            || key.starts_with("Portal.LibraryCard.Menu")
                            || key.starts_with("Portal.LibraryCard.Delete"))
                    {
                        keys.push(key.to_owned());
                    }
                }
            }
        }
        // Done and Failed are chosen through the function that names them, so they are listed here.
        keys.extend(["Portal.ThemeDelete.Done", "Portal.ThemeDelete.Failed"].map(str::to_owned));
        for needed in [
            "Portal.ThemeDelete.Title",
            "Portal.ThemeDelete.Body",
            "Portal.ThemeDelete.Keep",
            "Portal.ThemeDelete.Delete",
            "Portal.ThemeDelete.Playing",
            "Portal.LibraryCard.MenuDelete",
            "Portal.LibraryCard.DeletePlaying",
        ] {
            assert!(
                keys.iter().any(|key| key == needed),
                "{needed} is used by the code: {keys:?}"
            );
        }
        for key in keys {
            assert_ne!(rust_i18n::t!(&key, locale = "en"), key, "{key} has no English text");
        }
        assert!(!bin_name().is_empty(), "the bin has a name");
    }

    /// The paths the Theme Sharing dialog handed on.
    type Chosen = Rc<std::cell::RefCell<Vec<String>>>;

    /// A window in the language of `code` with the Theme Sharing dialog of `data` open.
    fn share_window<'a>(
        cx: &'a mut TestAppContext,
        code: &str,
        data: ReviewData,
    ) -> (Entity<ShareView>, Chosen, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| {
            i18n::apply_language(
                Language::from_code(code).expect("one of the 25 languages"),
                Source::Settings,
                cx,
            )
        });
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(900.), px(900.)));
        let chosen: Chosen = Rc::default();
        let sink = Rc::clone(&chosen);
        let view = window
            .update(|window, cx| open_share(data, None, move |path, _, _| sink.borrow_mut().push(path), window, cx));
        draw(window);
        (view, chosen, window)
    }

    #[test]
    fn share_export_names_the_file_after_the_clean_title_and_starts_in_the_desktop() {
        assert_eq!(export_file_name("Rain at Night"), "Rain at Night.zip");
        assert_eq!(export_file_name("a:b/c?*"), "abc.zip", "the legacy Clean.FileName");
        assert_eq!(
            export_file_name("Gece Ya\u{11f}murlar\u{131}"),
            "Gece Ya\u{11f}murlar\u{131}.zip"
        );
        let known = KnownFolders {
            entries: vec![
                (PathBuf::from("Profile"), KnownFolder::Profile),
                (PathBuf::from("Profile").join("Desktop"), KnownFolder::Desktop),
            ],
            case_insensitive: false,
        };
        assert_eq!(export_start_folder(&known), PathBuf::from("Profile").join("Desktop"));
        assert_eq!(
            export_start_folder(&KnownFolders::default()),
            PathBuf::new(),
            "an OS without a Desktop folder gives the dialog no start folder"
        );
    }

    #[gpui_kit::test]
    fn share_export_opens_the_save_dialog_with_the_clean_title(cx: &mut TestAppContext) {
        let scratch = Scratch::new("share-save");
        let theme = library_theme(scratch.0.clone(), "", None);
        let (view, chosen, window) = share_window(cx, "EN", data_of(&theme));
        assert!(has(window, "share-export-section"), "the Export Theme section is drawn");
        assert!(!window.did_prompt_for_new_path(), "nothing is asked before the click");

        click_named(window, "share-export");
        window.run_until_parked();
        draw(window);
        assert!(window.did_prompt_for_new_path(), "the native save dialog was asked for");
        assert!(
            view.read_with(window, |view, _| view.busy()),
            "the button waits for the person"
        );

        // The test platform answers with the folder the dialog started in; the person's choice goes on to the library handler.
        let expected = export_start_folder(&sucrose_platform::current().known_folders());
        let target = scratch.0.join("Chosen.zip");
        let answer = target.clone();
        window.simulate_new_path_selection(move |start| {
            assert_eq!(start, expected, "the dialog starts in the Desktop folder");
            Some(answer.clone())
        });
        window.run_until_parked();
        draw(window);
        assert_eq!(*chosen.borrow(), [target.to_string_lossy().into_owned()]);
        assert!(!target.exists(), "the dialog writes nothing: the service does");
        assert!(
            !view.read_with(window, |view, _| view.busy()),
            "the button is free again"
        );

        // A cancelled dialog hands on nothing.
        click_named(window, "share-export");
        window.run_until_parked();
        window.simulate_new_path_selection(|_| None);
        window.run_until_parked();
        draw(window);
        assert_eq!(chosen.borrow().len(), 1);
        assert!(!view.read_with(window, |view, _| view.busy()));
    }

    #[gpui_kit::test]
    fn share_export_of_a_premium_theme_shows_the_warning_and_sends_nothing(cx: &mut TestAppContext) {
        let scratch = Scratch::new("share-premium");
        fs::write(scratch.0.join("SucrosePremium.json"), b"{}").expect("the premium mark");
        let theme = library_theme(scratch.0.clone(), "", None);
        let (_view, chosen, window) = share_window(cx, "EN", data_of(&theme));

        click_named(window, "share-export");
        window.run_until_parked();
        draw(window);
        assert!(
            has(window, "share-premium-warning"),
            "the legacy Export Warning is shown"
        );
        assert!(!window.did_prompt_for_new_path(), "no save dialog is asked for");
        assert!(chosen.borrow().is_empty(), "nothing is handed on");
    }

    #[gpui_kit::test]
    fn share_dialog_keeps_the_export_button_disabled_while_the_service_works(cx: &mut TestAppContext) {
        let scratch = Scratch::new("share-busy");
        let theme = library_theme(scratch.0.clone(), "", None);
        let (view, _chosen, window) = share_window(cx, "EN", data_of(&theme));
        view.update(window, |view, cx| view.set_exporting(true, cx));
        draw(window);
        click_named(window, "share-export");
        window.run_until_parked();
        assert!(!window.did_prompt_for_new_path(), "a disabled button asks for nothing");
        view.update(window, |view, cx| view.set_exporting(false, cx));
        draw(window);
        click_named(window, "share-export");
        window.run_until_parked();
        assert!(window.did_prompt_for_new_path(), "free again");
    }

    fn share_edges(cx: &mut TestAppContext, code: &str) -> [Bounds<Pixels>; 4] {
        let scratch = Scratch::new("share-rtl");
        let theme = library_theme(scratch.0.clone(), "", None);
        let (_view, _chosen, window) = share_window(cx, code, data_of(&theme));
        [
            bounds(window, "share-thumbnail"),
            bounds(window, "share-title"),
            bounds(window, "share-export-section"),
            bounds(window, "share-export"),
        ]
    }

    #[gpui_kit::test]
    fn rtl_share_dialog_mirrors(cx: &mut TestAppContext) {
        let [thumbnail, title, section, button] = share_edges(cx, "EN");
        assert!(
            thumbnail.right() <= title.left(),
            "English: the thumbnail, then the title"
        );
        assert!(
            (f32::from(thumbnail.size.width) - 96.0).abs() < 0.5
                && (f32::from(thumbnail.size.height) - 60.0).abs() < 0.5,
            "the thumbnail is 96 x 60: {thumbnail:?}"
        );
        assert!(
            section.right() - button.right() < px(20.) && button.left() - section.left() > px(100.),
            "English: Export Theme at the right end of its section: {section:?} {button:?}"
        );
        for code in ["AR", "HE"] {
            let [thumbnail, title, section, button] = share_edges(cx, code);
            assert!(
                title.right() <= thumbnail.left(),
                "{code}: the thumbnail at the start (right) edge"
            );
            assert!(
                button.left() - section.left() < px(20.) && section.right() - button.right() > px(100.),
                "{code}: Export Theme at the left (end) edge of its section: {section:?} {button:?}"
            );
        }
    }

    #[test]
    fn share_every_text_resolves() {
        // Every key the Theme Sharing dialog and the card menu's Share Theme item pass to `tr(...)`, read from their sources, has an
        // English text, and so have the toasts the library chooses between.
        let mut keys: Vec<String> = Vec::new();
        for source in [include_str!("review.rs"), include_str!("../library/mod.rs")] {
            let production = source
                .split("\n#[cfg(test)]\nmod tests")
                .next()
                .expect("the production part");
            for opener in ["tr(\"", "tr_with(\""] {
                for part in production.split(opener).skip(1) {
                    if let Some(key) = part.split('"').next()
                        && key.starts_with("Portal.ThemeShare.")
                    {
                        keys.push(key.to_owned());
                    }
                }
            }
        }
        // The done toast is chosen in a call whose key is on its own line, so it is listed here.
        keys.extend(["Portal.LibraryCard.MenuShare", "Portal.ThemeShare.ExportDone"].map(str::to_owned));
        for needed in [
            "Portal.ThemeShare.Title",
            "Portal.ThemeShare.Close",
            "Portal.ThemeShare.ThemeExport",
            "Portal.ThemeShare.ExportBody",
            "Portal.ThemeShare.ExportDone",
            "Portal.ThemeShare.ExportFailed",
            "Portal.ThemeShare.ThemeExport.Premium.Title",
            "Portal.ThemeShare.ThemeExport.Premium.Message",
            "Portal.ThemeShare.ThemeExport.Premium.Close",
        ] {
            assert!(
                keys.iter().any(|key| key == needed),
                "{needed} is used by the code: {keys:?}"
            );
        }
        for key in keys {
            assert_ne!(rust_i18n::t!(&key, locale = "en"), key, "{key} has no English text");
        }
    }
}
