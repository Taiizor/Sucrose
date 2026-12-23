//! The Create Theme dialog (THEM-01, UI-SPEC "Theme dialogs (Round C)" Create Theme, E7): the header's Create Wallpaper opens step 1, the
//! type tiles; a tile opens step 2, the form of that type (all six). A Gif theme's source is a file: the form shows a drop zone (a button that opens the picker, and a drop target
//! for one file) where Url and YouTube have an address field. A Web theme's source is a page too, but the theme copies the whole
//! folder of the page: the form shows a picker button with the chosen path and, under it, the folder guard's panel (D-25), which
//! counts the folder on a background thread each time a page is picked. The fields follow the legacy dialog (`ThemeCreate.xaml`): the address, the cover and preview pickers, title,
//! description, author, contact and tags, each with its legacy label, hint and counter. Author and Contact are prefilled as the legacy
//! dialog did (the OS user name and a made-up example.com address).
//!
//! The Portal writes no file of the theme: Create Theme sends [PortalRequest::CreateTheme] and the dialog shows the stages the service
//! reports ([CreateStageView]) until the theme is in the library, then closes with a toast; a failure keeps the dialog editable.
//! The limits and the checks are the ones of [sucrose_core::author]; the service checks the fields again (T-05-92).
//!
//! GPUI's file picker has no filter, so the cover and the preview pickers show every file and a file of another type is refused here
//! with the field's hint as the error. The service refuses it again.

use std::{
    collections::BTreeSet,
    hash::{BuildHasher as _, Hasher as _},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::DialogId,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::{
    author::{
        self, ARGUMENTS_MAX, AUTHOR_MAX, CONTACT_MAX, COVER_EXTENSIONS, DESCRIPTION_MAX, FieldError,
        PREVIEW_EXTENSIONS, SOURCE_MAX, TAGS_TEXT_MAX, TITLE_MAX, ThemeFields,
    },
    guard::{GuardError, GuardLimits, GuardOutcome, GuardRefusal, scan_folder},
    theme::WallpaperType,
};
use sucrose_ipc::portal::{CreateFailure, CreateStageView, CreateThemeView, PortalRequest};

use super::{body, footer, import::middle_ellipsis};
use crate::{
    i18n::{tr, tr_with},
    ipc::ServiceLink,
    theme::{self, Mirror as _},
    toast,
};

/// Width of the dialog (UI-SPEC Layout "Theme dialogs (Round C)", Create Theme).
pub const CREATE_WIDTH: f32 = 640.0;
/// A type tile (UI-SPEC).
const TILE_SIZE: (f32, f32) = (184.0, 96.0);
/// A column of the two-column rows (the pickers, Author and Contact).
pub(super) const COLUMN_WIDTH: f32 = 288.0;
/// The tile that shows the chosen cover or preview.
const PICK_TILE: (f32, f32) = (96.0, 60.0);
/// The height of the description field.
pub(super) const DESCRIPTION_HEIGHT: f32 = 96.0;

/// The types that have a tile and a form, in the legacy order of the tiles, with the icon of the tile. UI-SPEC names the `Youtube` icon for the YouTube tile; the pinned icon set has no brand
/// icons, so the tile shows `SquarePlay`.
const TILES: [(WallpaperType, IconName); 6] = [
    (WallpaperType::Gif, IconName::Image),
    (WallpaperType::Url, IconName::Link),
    (WallpaperType::Web, IconName::Globe),
    (WallpaperType::Video, IconName::Video),
    (WallpaperType::YouTube, IconName::SquarePlay),
    (WallpaperType::Application, IconName::AppWindow),
];

/// The size of the drop zone of a file source (UI-SPEC: 592 x 96).
const DROP_ZONE: (f32, f32) = (592.0, 96.0);

/// The extensions of a theme's source file, for the types whose source is a file (the legacy picker filter of the type).
const GIF_EXTENSIONS: [&str; 1] = ["gif"];

/// The extensions of a Video theme's source file (the legacy picker filter of the type).
const VIDEO_EXTENSIONS: [&str; 13] = [
    "mp4", "avi", "mov", "mkv", "ogv", "flv", "wmv", "hevc", "webm", "mpeg", "mpeg1", "mpeg2", "mpeg4",
];

/// The extensions of a Web theme's source file (the legacy picker took HTML; the service takes these five, any letter case).
const WEB_EXTENSIONS: [&str; 5] = ["htm", "xml", "html", "shtml", "xhtml"];

/// The extensions of an Application theme's source file (the legacy picker took EXE; the service also takes an installer).
const APPLICATION_EXTENSIONS: [&str; 2] = ["exe", "msi"];

/// The extensions the source file of a theme of `kind` has, or none when its source is typed (an address).
pub(crate) fn source_extensions(kind: WallpaperType) -> Option<&'static [&'static str]> {
    match kind {
        WallpaperType::Gif => Some(&GIF_EXTENSIONS),
        WallpaperType::Video => Some(&VIDEO_EXTENSIONS),
        WallpaperType::Web => Some(&WEB_EXTENSIONS),
        WallpaperType::Application => Some(&APPLICATION_EXTENSIONS),
        WallpaperType::Url | WallpaperType::YouTube => None,
    }
}

/// Whether the theme of `kind` copies the whole folder of its source file: its source is chosen with a picker button and the
/// folder guard (D-25) looks at the folder, where Gif and Video have a drop zone.
fn is_folder_source(kind: WallpaperType) -> bool {
    matches!(kind, WallpaperType::Web | WallpaperType::Application)
}

/// The key of the picker's title for the source file of a theme of `kind`.
fn source_title_key(kind: WallpaperType) -> String {
    match kind {
        WallpaperType::Web => "Portal.ThemeCreate.WebSource.Title".to_owned(),
        WallpaperType::Application => "Portal.ThemeCreate.ApplicationSource.Title".to_owned(),
        other => format!("Portal.ThemeCreate.DragDrop.{}.Title", type_key(other)),
    }
}

/// The legacy name of a type in the keys of the dialog (`Portal.ThemeCreate.<name>` and its `.Description`).
pub fn type_key(kind: WallpaperType) -> &'static str {
    match kind {
        WallpaperType::Gif => "Gif",
        WallpaperType::Url => "Url",
        WallpaperType::Web => "Web",
        WallpaperType::Video => "Video",
        WallpaperType::YouTube => "YouTube",
        WallpaperType::Application => "Application",
    }
}

/// Where the dialog is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateStep {
    /// Step 1: the type tiles.
    Types,
    /// Step 2: the form of one type.
    Form(WallpaperType),
}

/// A field of the form that can show an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Field {
    /// The address (Url and YouTube).
    Source,
    /// The cover picker.
    Thumbnail,
    /// The preview picker.
    Preview,
    /// The title.
    Title,
    /// The description.
    Description,
    /// The author.
    Author,
    /// The contact.
    Contact,
    /// The tags.
    Tags,
    /// The arguments (Application only).
    Arguments,
}

impl Field {
    /// The fields typed into, in the reading order of the form.
    const TYPED: [Self; 7] = [
        Self::Source,
        Self::Title,
        Self::Description,
        Self::Author,
        Self::Contact,
        Self::Tags,
        Self::Arguments,
    ];

    /// The name of the field in test selectors.
    pub(super) fn slug(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Thumbnail => "thumbnail",
            Self::Preview => "preview",
            Self::Title => "title",
            Self::Description => "description",
            Self::Author => "author",
            Self::Contact => "contact",
            Self::Tags => "tags",
            Self::Arguments => "arguments",
        }
    }

    /// The field a refusal of the rules belongs to.
    pub(super) fn of_error(error: FieldError) -> Option<Self> {
        match error {
            FieldError::Url | FieldError::YouTube | FieldError::Source => Some(Self::Source),
            FieldError::Title => Some(Self::Title),
            FieldError::Description => Some(Self::Description),
            FieldError::Author => Some(Self::Author),
            FieldError::Contact => Some(Self::Contact),
            FieldError::Tags => Some(Self::Tags),
            FieldError::Arguments => Some(Self::Arguments),
        }
    }
}

/// What the typed fields hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Values {
    /// The address.
    pub source: String,
    /// The title.
    pub title: String,
    /// The description.
    pub description: String,
    /// The author.
    pub author: String,
    /// The contact.
    pub contact: String,
    /// The tags text, as typed.
    pub tags: String,
    /// The arguments text, as typed (Application only).
    pub arguments: String,
}

/// A set of fields that pass every rule, for the probe of [field_invalid].
fn probe(kind: WallpaperType) -> ThemeFields {
    ThemeFields {
        title: "Title".to_owned(),
        description: "Description".to_owned(),
        author: "Author".to_owned(),
        contact: "author@example.com".to_owned(),
        tags: Vec::new(),
        arguments: None,
        source: match kind {
            WallpaperType::Url => "https://example.com/".to_owned(),
            WallpaperType::YouTube => "https://www.youtube.com/watch?v=aaaaaaaaaaa".to_owned(),
            WallpaperType::Gif | WallpaperType::Web | WallpaperType::Video | WallpaperType::Application => {
                "source".to_owned()
            }
        },
    }
}

/// The refusal a bad address of a theme of `kind` is.
fn source_error(kind: WallpaperType) -> FieldError {
    match kind {
        WallpaperType::Url => FieldError::Url,
        WallpaperType::YouTube => FieldError::YouTube,
        WallpaperType::Gif | WallpaperType::Web | WallpaperType::Video | WallpaperType::Application => {
            FieldError::Source
        }
    }
}

/// Whether the rules of [sucrose_core::author] refuse `field`: the rest of the form is replaced by values that pass, so only this field can
/// be the refusal. A picker field never fails here (a refused pick is not kept).
pub fn field_invalid(kind: WallpaperType, values: &Values, field: Field) -> bool {
    let mut fields = probe(kind);
    let expected = match field {
        Field::Source => {
            fields.source.clone_from(&values.source);
            source_error(kind)
        }
        Field::Title => {
            fields.title.clone_from(&values.title);
            FieldError::Title
        }
        Field::Description => {
            fields.description.clone_from(&values.description);
            FieldError::Description
        }
        Field::Author => {
            fields.author.clone_from(&values.author);
            FieldError::Author
        }
        Field::Contact => {
            fields.contact.clone_from(&values.contact);
            FieldError::Contact
        }
        Field::Arguments => {
            fields.arguments = Some(values.arguments.clone());
            FieldError::Arguments
        }
        Field::Tags => match author::parse_tags(&values.tags) {
            Ok(tags) => {
                fields.tags = tags;
                FieldError::Tags
            }
            Err(_) => return true,
        },
        Field::Thumbnail | Field::Preview => return false,
    };
    author::validate_fields(&fields, kind) == Err(expected)
}

/// The typed fields the rules refuse.
pub fn invalid_fields(kind: WallpaperType, values: &Values) -> BTreeSet<Field> {
    Field::TYPED
        .into_iter()
        .filter(|field| field_invalid(kind, values, *field))
        .collect()
}

/// The first `max` UTF-16 units of `text` (whole characters).
fn cut(text: &str, max: usize) -> String {
    let mut kept = String::new();
    for character in text.chars() {
        if author::length(&kept) + character.len_utf16() > max {
            break;
        }
        kept.push(character);
    }
    kept
}

/// The Author field's start text: the OS user name, as the legacy dialog did (`ThemeCreate.GetAuthor`). Empty when the OS names none.
pub fn prefill_name() -> String {
    let name = ["USERNAME", "USER"]
        .iter()
        .find_map(|variable| std::env::var(variable).ok().filter(|value| !value.trim().is_empty()))
        .unwrap_or_default();
    cut(name.trim(), AUTHOR_MAX)
}

/// The Contact field's start text: `<name>@example.com` or `https://<name>.example.com`, lower case, as the legacy dialog made it
/// (`ThemeCreate.GetContact`).
pub fn prefill_contact(name: &str, mail: bool) -> String {
    let text = if mail {
        format!("{name}@example.com")
    } else {
        format!("https://{name}.example.com")
    };
    text.to_lowercase()
}

/// One random bit: the legacy dialog chose the form of the contact by chance.
fn coin() -> bool {
    std::collections::hash_map::RandomState::new().build_hasher().finish() & 1 == 1
}

/// The key of the line that names a stage of the create; none for the ends.
fn progress_key(stage: &CreateStageView) -> Option<&'static str> {
    match stage {
        CreateStageView::Copying => Some("Portal.ThemeCreate.Progress.Copying"),
        CreateStageView::Preview => Some("Portal.ThemeCreate.Progress.Preview"),
        CreateStageView::Cover => Some("Portal.ThemeCreate.Progress.Cover"),
        CreateStageView::Writing => Some("Portal.ThemeCreate.Progress.Writing"),
        CreateStageView::Done { .. }
        | CreateStageView::Started { .. }
        | CreateStageView::Failed(_)
        | CreateStageView::Cancelled => None,
    }
}

/// The key of the error line of a refusal.
pub(super) fn error_key(error: FieldError) -> &'static str {
    match error {
        FieldError::Title => "Portal.ThemeCreate.Error.Title",
        FieldError::Description => "Portal.ThemeCreate.Error.Description",
        FieldError::Author => "Portal.ThemeCreate.Error.Author",
        FieldError::Contact => "Portal.ThemeCreate.Error.Contact",
        FieldError::Tags => "Portal.ThemeCreate.Error.Tags",
        FieldError::Arguments => "Portal.ThemeCreate.Error.Arguments",
        FieldError::Url => "Portal.ThemeCreate.Error.Url",
        FieldError::YouTube => "Portal.ThemeCreate.Error.YouTube",
        FieldError::Source => "Portal.ThemeCreate.Error.Source",
    }
}

/// The reason line of a failed create; `folder` is the folder of the chosen file, which a guard refusal names.
fn reason(failure: CreateFailure, folder: &str) -> SharedString {
    match failure {
        CreateFailure::Invalid(error) => tr(error_key(error)),
        CreateFailure::Locked => tr("Portal.ThemeCreate.Lock.Message"),
        CreateFailure::Access => tr("Portal.ThemeCreate.Access.Message"),
        CreateFailure::Library => tr("Portal.ThemeImport.LocationError"),
        CreateFailure::Guard(refusal) => guard_refused_text(refusal, folder, std::env::consts::OS),
    }
}

/// What the folder guard says about the folder of the chosen file, as the panel shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardView {
    /// The folder is being counted.
    Scanning,
    /// The scan answered.
    Answer(GuardOutcome),
    /// The folder cannot be read (a locked or missing folder): handled like a refusal, with the "no access" text.
    Unreadable,
}

/// The key of the reason a folder is refused, which finishes "Sucrose won't copy {path} because ...". `os` is the value
/// of `std::env::consts::OS`: macOS has no kinds of its own in the guard, so its Applications folders arrive as Program
/// Files and /System and /Library as the Windows folder, and are named for what they are there.
fn guard_reason_key(refusal: GuardRefusal, os: &str) -> &'static str {
    match refusal {
        GuardRefusal::ProgramFiles if os == "macos" => "Portal.ThemeCreate.Guard.Reason.Applications",
        GuardRefusal::Windows if os == "macos" => "Portal.ThemeCreate.Guard.Reason.System",
        GuardRefusal::Drive => "Portal.ThemeCreate.Guard.Reason.Drive",
        GuardRefusal::Profile => "Portal.ThemeCreate.Guard.Reason.Profile",
        GuardRefusal::Desktop => "Portal.ThemeCreate.Guard.Reason.Desktop",
        GuardRefusal::Documents => "Portal.ThemeCreate.Guard.Reason.Documents",
        GuardRefusal::Downloads => "Portal.ThemeCreate.Guard.Reason.Downloads",
        GuardRefusal::ProgramFiles => "Portal.ThemeCreate.Guard.Reason.ProgramFiles",
        GuardRefusal::Windows => "Portal.ThemeCreate.Guard.Reason.Windows",
        GuardRefusal::TooLarge { .. } => "Portal.ThemeCreate.Guard.Reason.TooLarge",
        GuardRefusal::TooMany { .. } => "Portal.ThemeCreate.Guard.Reason.TooMany",
    }
}

/// The sentence of a refused folder: the reason (with the limit and what was counted when it is a size or a count) and the advice.
fn guard_refused_text(refusal: GuardRefusal, folder: &str, os: &str) -> SharedString {
    let reason = match refusal {
        GuardRefusal::TooLarge { bytes } => tr_with(
            guard_reason_key(refusal, os),
            &[
                ("limit", &super::review::size_text(GuardLimits::DEFAULT.refuse_bytes)),
                ("size", &super::review::size_text(bytes)),
            ],
        ),
        GuardRefusal::TooMany { files } => tr_with(
            guard_reason_key(refusal, os),
            &[
                ("limit", &GuardLimits::DEFAULT.refuse_files.to_string()),
                ("count", &files.to_string()),
            ],
        ),
        _ => tr(guard_reason_key(refusal, os)),
    };
    tr_with(
        "Portal.ThemeCreate.Guard.Refused",
        &[("path", folder), ("reason", reason.as_ref())],
    )
}

/// "Files: n. Size: s." for a folder that is ready or large.
fn guard_details(files: u64, bytes: u64) -> String {
    let files = tr_with("Portal.ThemeCreate.Guard.Files", &[("count", &files.to_string())]);
    let size = tr_with(
        "Portal.ThemeCreate.Guard.Size",
        &[("size", &super::review::size_text(bytes))],
    );
    format!("{files} {size}")
}

/// Which picker a pick belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Thumbnail,
    Preview,
}

/// The dialog's state: the step, the fields and where a create is.
pub struct CreateDialog {
    link: ServiceLink,
    step: CreateStep,
    source: Entity<InputState>,
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    author: Entity<InputState>,
    contact: Entity<InputState>,
    tags: Entity<InputState>,
    arguments: Entity<InputState>,
    thumbnail: Option<String>,
    preview: Option<String>,
    /// The file chosen as the source of a theme whose source is a file (a Gif or Video theme).
    source_file: Option<String>,
    /// The size of that file, once it was read on the background executor.
    source_size: Option<u64>,
    _source_size_task: Option<Task<()>>,
    /// What the folder guard says about the folder of the chosen file (Web and Application themes); none before a file is chosen.
    guard: Option<GuardView>,
    /// Counts the scans: an answer for an older scan than the newest is dropped.
    guard_run: u64,
    /// Set to stop the scan that runs; each scan has its own flag.
    guard_cancel: Arc<AtomicBool>,
    _guard_task: Option<Task<()>>,
    errors: BTreeSet<Field>,
    /// The key of the stage line while a create runs.
    creating: Option<&'static str>,
    failure: Option<CreateFailure>,
    /// Stop Creating was pressed and the service has not answered yet.
    stopping: bool,
    /// Whether the Portal is registered with the service: with the link down a request is dropped, so Create Theme waits.
    connected: bool,
    /// The form says the connection to the service was lost (while the link is down), instead of a failure the service reported.
    lost: bool,
    /// The title as it was sent: the toast names the theme by it.
    sent_title: String,
    dialog: Option<DialogId>,
    tile_focus: FocusHandle,
    create_focus: FocusHandle,
    drop_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl CreateDialog {
    fn new(link: ServiceLink, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let line = |hint: &str, max: usize, window: &mut Window, cx: &mut Context<Self>| {
            let hint = tr(hint);
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    // WPF's MaxLength: an edit that would pass the limit is refused.
                    .validate(move |text, _| author::length(text) <= max)
            })
        };
        let source = line("Portal.ThemeCreate.ThemeUrl.Hint", SOURCE_MAX, window, cx);
        let title = line("Portal.ThemeCreate.ThemeTitle.Hint", TITLE_MAX, window, cx);
        let author = line("Portal.ThemeCreate.ThemeAuthor.Hint", AUTHOR_MAX, window, cx);
        let contact = line("Portal.ThemeCreate.ThemeContact.Hint", CONTACT_MAX, window, cx);
        let tags = line("Portal.ThemeCreate.ThemeTags.Hint", TAGS_TEXT_MAX, window, cx);
        let arguments = line("Portal.ThemeCreate.ThemeArguments.Hint", ARGUMENTS_MAX, window, cx);
        let description_hint = tr("Portal.ThemeCreate.ThemeDescription.Hint");
        let description = cx.new(|cx| TextareaState::new(window, cx).rows(3).placeholder(description_hint));
        let mut subscriptions = Vec::new();
        for (field, state) in [
            (Field::Source, &source),
            (Field::Title, &title),
            (Field::Author, &author),
            (Field::Contact, &contact),
            (Field::Tags, &tags),
            (Field::Arguments, &arguments),
        ] {
            subscriptions.push(cx.subscribe(state, move |this, _, event: &InputEvent, cx| {
                this.on_input(field, event, cx);
            }));
        }
        subscriptions.push(cx.subscribe(&description, |this, _, event: &InputEvent, cx| {
            this.on_input(Field::Description, event, cx);
        }));
        Self {
            link,
            step: CreateStep::Types,
            source,
            title,
            description,
            author,
            contact,
            tags,
            arguments,
            thumbnail: None,
            preview: None,
            source_file: None,
            source_size: None,
            _source_size_task: None,
            guard: None,
            guard_run: 0,
            guard_cancel: Arc::new(AtomicBool::new(false)),
            _guard_task: None,
            errors: BTreeSet::new(),
            creating: None,
            failure: None,
            stopping: false,
            connected: super::link_up(cx),
            lost: !super::link_up(cx),
            sent_title: String::new(),
            dialog: None,
            tile_focus: cx.focus_handle(),
            create_focus: cx.focus_handle(),
            drop_focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// The guard's state for the chosen file.
    #[cfg(test)]
    pub fn guard(&self) -> Option<GuardView> {
        self.guard
    }

    /// Whether the guard forbids Create Theme: the folder was refused or cannot be read. Until another file is chosen.
    pub fn guard_blocks(&self) -> bool {
        match self.guard {
            Some(GuardView::Answer(GuardOutcome::Refused(_)) | GuardView::Unreadable) => true,
            Some(GuardView::Scanning | GuardView::Answer(_)) | None => false,
        }
    }

    /// The folder of the chosen file, as text.
    fn guard_folder(&self) -> String {
        self.source_file
            .as_deref()
            .and_then(|file| std::path::Path::new(file).parent())
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Stops the scan that runs and forgets what the guard said.
    fn reset_guard(&mut self) {
        self.guard_cancel.store(true, Ordering::Relaxed);
        self.guard = None;
        self._guard_task = None;
    }

    /// Starts the scan of the folder of the chosen file on the background executor; the newest scan's answer is the only one kept.
    fn start_guard(&mut self, cx: &mut Context<Self>) {
        self.reset_guard();
        let Some(folder) = self
            .source_file
            .as_deref()
            .and_then(|file| std::path::Path::new(file).parent())
            .map(std::path::Path::to_path_buf)
        else {
            return;
        };
        self.guard_run += 1;
        let run = self.guard_run;
        let stop = Arc::new(AtomicBool::new(false));
        self.guard_cancel = Arc::clone(&stop);
        self.guard = Some(GuardView::Scanning);
        let scan = cx.background_executor().spawn(async move {
            let known = sucrose_platform::current().known_folders();
            scan_folder(&folder, &known, GuardLimits::DEFAULT, &stop)
        });
        self._guard_task = Some(cx.spawn(async move |this, cx| {
            let answer = scan.await;
            this.update(cx, |this, cx| this.on_guard(run, answer, cx)).ok();
        }));
        cx.notify();
    }

    /// The scan `run` answered. An answer of an older scan, or of a file that is no longer chosen, is dropped.
    fn on_guard(&mut self, run: u64, answer: Result<GuardOutcome, GuardError>, cx: &mut Context<Self>) {
        if run != self.guard_run || self.source_file.is_none() {
            return;
        }
        match answer {
            Ok(outcome) => self.guard = Some(GuardView::Answer(outcome)),
            Err(GuardError::Cancelled) => return,
            Err(GuardError::Unreadable(error)) => {
                tracing::info!(%error, "the folder of a chosen file cannot be counted");
                self.guard = Some(GuardView::Unreadable);
            }
        }
        cx.notify();
    }

    /// The step the dialog shows.
    pub fn step(&self) -> CreateStep {
        self.step
    }

    /// Whether a create runs: the form is read-only and the dialog cannot be closed.
    pub fn creating(&self) -> bool {
        self.creating.is_some()
    }

    /// The fields in error.
    #[cfg(test)]
    pub fn errors(&self) -> &BTreeSet<Field> {
        &self.errors
    }

    /// The chosen cover and preview.
    #[cfg(test)]
    pub fn picked(&self) -> (Option<&str>, Option<&str>) {
        (self.thumbnail.as_deref(), self.preview.as_deref())
    }

    /// What the typed fields hold now; the source of a theme whose source is a file is the chosen file.
    pub fn values(&self, cx: &App) -> Values {
        let file_source = matches!(self.step, CreateStep::Form(kind) if source_extensions(kind).is_some());
        Values {
            source: if file_source {
                self.source_file.clone().unwrap_or_default()
            } else {
                self.source.read(cx).value().to_string()
            },
            title: self.title.read(cx).value().to_string(),
            description: self.description.read(cx).value().to_string(),
            author: self.author.read(cx).value().to_string(),
            contact: self.contact.read(cx).value().to_string(),
            tags: self.tags.read(cx).value().to_string(),
            arguments: self.arguments.read(cx).value().to_string(),
        }
    }

    /// The focus handle of a typed field.
    fn focus_of(&self, field: Field, cx: &App) -> Option<FocusHandle> {
        match field {
            Field::Source => match self.step {
                CreateStep::Form(kind) if source_extensions(kind).is_some() => Some(self.drop_focus.clone()),
                _ => Some(self.source.focus_handle(cx)),
            },
            Field::Title => Some(self.title.focus_handle(cx)),
            Field::Description => Some(self.description.focus_handle(cx)),
            Field::Author => Some(self.author.focus_handle(cx)),
            Field::Contact => Some(self.contact.focus_handle(cx)),
            Field::Tags => Some(self.tags.focus_handle(cx)),
            Field::Arguments => Some(self.arguments.focus_handle(cx)),
            Field::Thumbnail | Field::Preview => None,
        }
    }

    /// The first control of the step takes the focus: the first tile, or the address.
    fn focus_first(&self, window: &mut Window, cx: &mut Context<Self>) {
        let handle = match self.step {
            CreateStep::Types => Some(self.tile_focus.clone()),
            CreateStep::Form(_) => self.focus_of(Field::Source, cx),
        };
        if let Some(handle) = handle {
            window.focus(&handle, cx);
        }
    }

    /// Whether the Create Theme button holds the focus: Enter presses it only then.
    fn create_focused(&self, window: &Window) -> bool {
        self.create_focus.is_focused(window)
    }

    /// Sets a typed field's text without any check.
    fn set_text(&self, field: Field, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.to_owned();
        match field {
            Field::Source => self.source.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Title => self.title.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Description => self
                .description
                .update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Author => self.author.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Contact => self.contact.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Tags => self.tags.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Arguments => self.arguments.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Thumbnail | Field::Preview => {}
        }
    }

    /// Opens the form of `kind`: nothing typed for another type is kept, Author and Contact start as the legacy dialog
    /// made them and the address is `source` when one is given.
    fn enter(&mut self, kind: WallpaperType, source: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        for field in Field::TYPED {
            self.set_text(field, "", window, cx);
        }
        let name = prefill_name();
        let contact = prefill_contact(&name, coin());
        self.set_text(Field::Author, &name, window, cx);
        self.set_text(Field::Contact, &contact, window, cx);
        self.source_file = None;
        self.source_size = None;
        self._source_size_task = None;
        self.reset_guard();
        self.thumbnail = None;
        self.preview = None;
        self.errors.clear();
        self.step = CreateStep::Form(kind);
        if let Some(source) = source {
            if source_extensions(kind).is_some() {
                self.choose_source(std::path::Path::new(&source), window, cx);
            } else {
                self.set_text(Field::Source, &source, window, cx);
            }
        }
        self.failure = None;
        cx.notify();
        let focus = self.focus_of(Field::Source, cx);
        if let Some(focus) = focus {
            // The form of the new step is drawn after this update; the focus goes to its first control once it is.
            cx.defer_in(window, move |_, window, cx| window.focus(&focus, cx));
        }
    }

    /// [`Self::enter`] with the title and the description a dropped file prefills.
    fn enter_with(&mut self, start: Start, window: &mut Window, cx: &mut Context<Self>) {
        let Start { kind, source, texts } = start;
        self.enter(kind, Some(source), window, cx);
        if let (Some((title, description)), true) = (texts, self.creating.is_none()) {
            self.set_text(Field::Title, &title, window, cx);
            self.set_text(Field::Description, &description, window, cx);
        }
    }

    /// Back to the tiles; nothing typed is kept.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.creating.is_some() || self.step == CreateStep::Types {
            return;
        }
        self.step = CreateStep::Types;
        self.errors.clear();
        self.failure = None;
        self.reset_guard();
        cx.notify();
        let focus = self.tile_focus.clone();
        window.on_next_frame(move |window, cx| window.focus(&focus, cx));
    }

    /// A typed field changed or lost the focus.
    fn on_input(&mut self, field: Field, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                // A field in error is checked again while it is typed into, so the error goes as soon as it is fixed.
                if self.errors.contains(&field) {
                    self.check(field, cx);
                }
                cx.notify();
            }
            // A field is also checked when it loses the focus.
            InputEvent::Blur => self.check(field, cx),
            _ => {}
        }
    }

    /// Checks one field and shows or clears its error.
    fn check(&mut self, field: Field, cx: &mut Context<Self>) {
        let CreateStep::Form(kind) = self.step else {
            return;
        };
        if self.creating.is_some() {
            return;
        }
        let values = self.values(cx);
        if field_invalid(kind, &values, field) {
            self.errors.insert(field);
        } else {
            self.errors.remove(&field);
        }
        cx.notify();
    }

    /// The click on Create Theme: the fields are checked and, when all pass, the request goes to the service.
    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let CreateStep::Form(kind) = self.step else {
            return;
        };
        // A refused folder cannot be copied by any button: Create Theme waits for another file.
        if self.creating.is_some() || self.guard_blocks() || !self.connected {
            return;
        }
        let values = self.values(cx);
        let invalid = invalid_fields(kind, &values);
        self.failure = None;
        self.errors
            .retain(|field| matches!(field, Field::Thumbnail | Field::Preview));
        self.errors.extend(invalid.iter().copied());
        if let Some(first) = invalid.iter().next().copied() {
            if let Some(handle) = self.focus_of(first, cx) {
                window.focus(&handle, cx);
            }
            cx.notify();
            return;
        }
        let tags = author::parse_tags(&values.tags).unwrap_or_default();
        self.sent_title.clone_from(&values.title);
        self.stopping = false;
        self.creating = Some("Portal.ThemeCreate.Progress.Copying");
        self.link.send(PortalRequest::CreateTheme(CreateThemeView {
            kind,
            source: values.source,
            thumbnail: self.thumbnail.clone(),
            preview: self.preview.clone(),
            title: values.title,
            description: values.description,
            author: values.author,
            contact: values.contact,
            tags,
            arguments: (kind == WallpaperType::Application && !values.arguments.is_empty()).then_some(values.arguments),
        }));
        cx.notify();
    }

    /// The picker of a cover or a preview: the native picker opens (it has no file filter) and the chosen file is checked.
    fn pick(&mut self, which: Pick, window: &mut Window, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        let title = match which {
            Pick::Thumbnail => "Portal.ThemeCreate.ThemeThumbnail.Title",
            Pick::Preview => "Portal.ThemeCreate.ThemePreview.Title",
        };
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(title)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, _, cx| this.set_pick(which, &path, cx)).ok();
        })
        .detach();
    }

    /// A file was picked: a file of the wrong type is refused with the field's hint, any other is kept.
    fn set_pick(&mut self, which: Pick, path: &std::path::Path, cx: &mut Context<Self>) {
        let Some(text) = path.to_str() else {
            tracing::info!("a picked file with a name that is not text was left out of the create form");
            return;
        };
        let (field, allowed) = match which {
            Pick::Thumbnail => (Field::Thumbnail, &COVER_EXTENSIONS[..]),
            Pick::Preview => (Field::Preview, &PREVIEW_EXTENSIONS[..]),
        };
        if author::has_extension(text, allowed) {
            match which {
                Pick::Thumbnail => self.thumbnail = Some(text.to_owned()),
                Pick::Preview => self.preview = Some(text.to_owned()),
            }
            self.errors.remove(&field);
        } else {
            self.errors.insert(field);
        }
        cx.notify();
    }

    /// Remove File: the choice goes and the note about the default comes back.
    fn remove_pick(&mut self, which: Pick, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        match which {
            Pick::Thumbnail => {
                self.thumbnail = None;
                self.errors.remove(&Field::Thumbnail);
            }
            Pick::Preview => {
                self.preview = None;
                self.errors.remove(&Field::Preview);
            }
        }
        cx.notify();
    }

    /// Stop Creating: no confirmation (nothing is lost, the partial work is removed). The service answers [`CreateStageView::Cancelled`]
    /// (or the end the create had already reached) and the form is editable again.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if self.creating.is_none() || self.stopping {
            return;
        }
        self.stopping = true;
        self.link.send(PortalRequest::CancelCreate);
        cx.notify();
    }

    /// Whether Stop Creating was pressed and the answer is still awaited.
    pub fn stopping(&self) -> bool {
        self.stopping
    }

    /// The drop zone's picker: the native picker opens (it has no file filter) and the chosen file is checked.
    fn pick_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let CreateStep::Form(kind) = self.step else {
            return;
        };
        if self.creating.is_some() || source_extensions(kind).is_none() {
            return;
        }
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(&source_title_key(kind))),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update_in(cx, |this, window, cx| this.choose_source(&path, window, cx))
                .ok();
        })
        .detach();
    }

    /// Files were dropped on the drop zone: one file is the source; any other number is refused like a file of the wrong type.
    fn dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        match paths.paths() {
            [path] => self.choose_source(path, window, cx),
            _ => {
                self.errors.insert(Field::Source);
                cx.notify();
            }
        }
    }

    /// A file was chosen as the source: a file of the wrong type is refused with the field's error, any other is kept and its
    /// size is read on the background executor.
    fn choose_source(&mut self, path: &std::path::Path, _window: &mut Window, cx: &mut Context<Self>) {
        let CreateStep::Form(kind) = self.step else {
            return;
        };
        let Some(extensions) = source_extensions(kind) else {
            return;
        };
        let Some(text) = path.to_str() else {
            tracing::info!("a chosen file with a name that is not text was left out of the create form");
            return;
        };
        self.source_size = None;
        self._source_size_task = None;
        self.reset_guard();
        if !author::has_extension(text, extensions) {
            self.source_file = None;
            self.errors.insert(Field::Source);
            cx.notify();
            return;
        }
        self.source_file = Some(text.to_owned());
        self.errors.remove(&Field::Source);
        if is_folder_source(kind) {
            // The folder of the file is counted on a background thread, each time a file is chosen.
            self.start_guard(cx);
        }
        let file = path.to_owned();
        let measure = cx
            .background_executor()
            .spawn(async move { std::fs::metadata(&file).ok().map(|meta| meta.len()) });
        let chosen = text.to_owned();
        self._source_size_task = Some(cx.spawn(async move |this, cx| {
            let size = measure.await;
            this.update(cx, |this, cx| {
                // An answer for a file that is no longer the chosen one is dropped.
                if this.source_file.as_deref() == Some(chosen.as_str()) {
                    this.source_size = size;
                    cx.notify();
                }
            })
            .ok();
        }));
        cx.notify();
    }

    /// Remove File on the drop zone: the zone is empty again.
    fn remove_source(&mut self, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        self.source_file = None;
        self.source_size = None;
        self._source_size_task = None;
        self.reset_guard();
        self.errors.remove(&Field::Source);
        cx.notify();
    }

    /// The service reported a stage of the create. Returns whether the theme is in the library now, so the caller scans it again.
    fn on_stage(&mut self, stage: CreateStageView, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(key) = progress_key(&stage) {
            if self.creating.is_some() {
                self.creating = Some(key);
                cx.notify();
            }
            return false;
        }
        match stage {
            CreateStageView::Done { .. } | CreateStageView::Started { .. } => {
                self.stopping = false;
                let key = if matches!(stage, CreateStageView::Started { .. }) {
                    "Portal.ThemeCreate.CreatedStarted"
                } else {
                    "Portal.ThemeCreate.Created"
                };
                toast::show_info(tr_with(key, &[("title", &self.sent_title)]), window, cx);
                // A dialog the person went on typing in (the link broke and came back) is left open.
                if self.creating.take().is_some()
                    && let Some(id) = self.dialog.take()
                {
                    window.close_dialog_by_id(id, cx);
                    cx.set_global(Open(None));
                }
                cx.notify();
                true
            }
            CreateStageView::Cancelled => {
                // The create was stopped: the form is editable again with everything the person typed, and no line says it failed.
                self.stopping = false;
                if self.creating.take().is_some() {
                    self.failure = None;
                    cx.notify();
                }
                false
            }
            CreateStageView::Failed(failure) => {
                self.stopping = false;
                if self.creating.take().is_none() {
                    return false;
                }
                self.failure = Some(failure);
                match failure {
                    // The service's own check refused the folder: the panel shows the same refusal.
                    CreateFailure::Guard(refusal) => {
                        self.guard = Some(GuardView::Answer(GuardOutcome::Refused(refusal)));
                    }
                    CreateFailure::Invalid(error) => {
                        if let Some(field) = Field::of_error(error) {
                            self.errors.insert(field);
                            if let Some(handle) = self.focus_of(field, cx) {
                                window.focus(&handle, cx);
                            }
                        }
                    }
                    CreateFailure::Locked => open_notice(
                        "Portal.ThemeCreate.Lock.Title",
                        "Portal.ThemeCreate.Lock.Message",
                        "Portal.ThemeCreate.Lock.Close",
                        window,
                        cx,
                    ),
                    CreateFailure::Access => open_notice(
                        "Portal.ThemeCreate.Access.Title",
                        "Portal.ThemeCreate.Access.Message",
                        "Portal.ThemeCreate.Access.Close",
                        window,
                        cx,
                    ),
                    CreateFailure::Library => {}
                }
                cx.notify();
                false
            }
            CreateStageView::Copying | CreateStageView::Preview | CreateStageView::Cover | CreateStageView::Writing => {
                false
            }
        }
    }

    /// The link to the service came up or went down. Down: no answer comes any more, so a create that runs ends with the failure
    /// line and the form is editable again, and Create Theme waits for the link (a request sent now would be dropped).
    fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        self.connected = connected;
        // The cause is the lost connection, not the library folder: the line says so while the link is down.
        self.lost = !connected;
        if !connected {
            self.stopping = false;
            self.creating = None;
            self.failure = None;
        }
        cx.notify();
    }

    /// Whether the dialog is registered with the service (the link is up).
    pub fn connected(&self) -> bool {
        self.connected
    }
}

/// The dialog that is open, if any: the Portal's event handler routes the service's stages to it.
#[derive(Default)]
struct Open(Option<WeakEntity<CreateDialog>>);

impl Global for Open {}

/// The open dialog.
pub fn open_form(cx: &App) -> Option<Entity<CreateDialog>> {
    cx.try_global::<Open>()
        .and_then(|open| open.0.as_ref())
        .and_then(WeakEntity::upgrade)
}

/// The File in Use and Access Warning dialogs (legacy `Lock.*` and `Access.*`): one message and the button Choose Another File, which closes
/// only this dialog, so the form is there to pick again.
fn open_notice(title: &'static str, message: &'static str, close: &'static str, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, window, _cx| {
        dialog
            .title(tr(title))
            .w(px(super::DIALOG_WIDTH))
            .child(body(
                window,
                [div()
                    .debug_selector(|| "create-notice-message".to_string())
                    .text_sm()
                    .child(tr(message))
                    .into_any_element()],
            ))
            .footer(
                footer().child(
                    div().debug_selector(|| "create-notice-close".to_string()).child(
                        Button::new("create-notice-close")
                            .primary()
                            .label(tr(close))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
                ),
            )
    });
}

/// The header's Create Wallpaper: the dialog opens on the type tiles. With the dialog open already nothing happens.
pub fn open_create(link: ServiceLink, window: &mut Window, cx: &mut App) {
    open(None, link, window, cx);
}

/// Opens the dialog on the form of `kind` with `source` in the address field, skipping the tiles (a dropped file or address, 05-50).
/// An open dialog that does not create changes to that form. A dropped `.url` file's address opens it this way (legacy
/// `ProcessInitialUrl`: the address only).
pub fn prefill(kind: WallpaperType, source: String, link: ServiceLink, window: &mut Window, cx: &mut App) {
    open(
        Some(Start {
            kind,
            source,
            texts: None,
        }),
        link,
        window,
        cx,
    );
}

/// Opens the dialog on the form of `kind` with the file `path` chosen as its source and, as the legacy
/// `ProcessInitialFileAsync` did, the title and the description prefilled from the file's name (a dropped file, 05-50).
pub fn prefill_file(kind: WallpaperType, path: &std::path::Path, link: ServiceLink, window: &mut Window, cx: &mut App) {
    let Some(source) = path.to_str().map(str::to_owned) else {
        tracing::info!("a dropped file with a name that is not text was left out of the create form");
        return;
    };
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_owned();
    let texts = (author::prefill_title(&name), author::prefill_description(&name, kind));
    open(
        Some(Start {
            kind,
            source,
            texts: Some(texts),
        }),
        link,
        window,
        cx,
    );
}

/// Opens the Edit Theme dialog of `data` (THEM-02) beside the Create dialog: it shares this file's field block, limits and checks and lives in
/// [`super::edit`]. `connected` is whether the Portal is registered with the service. With an Edit dialog open already nothing happens.
pub fn open_edit(data: super::edit::EditData, link: ServiceLink, connected: bool, window: &mut Window, cx: &mut App) {
    super::edit::open(data, link, connected, window, cx);
}

/// Where a prefilled dialog starts: the type, its source and, for a dropped file, the title and the description.
struct Start {
    kind: WallpaperType,
    source: String,
    texts: Option<(String, String)>,
}

/// Opens the dialog, or moves the open one to `start`.
fn open(start: Option<Start>, link: ServiceLink, window: &mut Window, cx: &mut App) {
    if let Some(form) = open_form(cx) {
        if let Some(start) = start {
            form.update(cx, |form, cx| form.enter_with(start, window, cx));
        }
        return;
    }
    let form = cx.new(|cx| CreateDialog::new(link, window, cx));
    let heading = cx.new(|cx| CreateTitle::new(form.clone(), cx));
    let actions = cx.new(|cx| CreateFooter::new(form.clone(), cx));
    cx.set_global(Open(Some(form.downgrade())));
    if let Some(start) = start {
        form.update(cx, |form, cx| form.enter_with(start, window, cx));
    }
    let shown = form.clone();
    let id = window.open_dialog(cx, move |dialog, _window, _cx| {
        let (cancel_form, ok_form) = (shown.clone(), shown.clone());
        dialog
            .title(heading.clone())
            .w(px(CREATE_WIDTH))
            .close_button(false)
            // Escape and a click outside close the dialog unless a create runs.
            .on_cancel(move |_, _, cx| !cancel_form.read(cx).creating())
            // Enter never presses Create Theme unless the button holds the focus.
            .on_ok(move |_, window, cx| {
                ok_form.update(cx, |form, cx| {
                    if form.create_focused(window) {
                        form.submit(window, cx);
                    }
                });
                false
            })
            .on_close(|_, _, cx| cx.set_global(Open(None)))
            .child(shown.clone())
            .footer(actions.clone())
    });
    form.update(cx, |form, _| form.dialog = Some(id));
    // The first control takes the focus once the dialog is drawn; closing the dialog gives the focus back to the control that opened it.
    let first = form.clone();
    window.on_next_frame(move |window, cx| first.update(cx, |form, cx| form.focus_first(window, cx)));
}

/// The service reported a stage of the create. With no dialog open the stage is ignored. Returns whether the theme is in the library
/// (the caller scans it again).
pub fn on_stage(stage: CreateStageView, window: &mut Window, cx: &mut App) -> bool {
    let Some(form) = open_form(cx) else {
        return false;
    };
    form.update(cx, |form, cx| form.on_stage(stage, window, cx))
}

/// The link to the service came up or went down: an open dialog follows it (down, it stops waiting).
pub fn set_connected(connected: bool, cx: &mut App) {
    if let Some(form) = open_form(cx) {
        form.update(cx, |form, cx| form.set_connected(connected, cx));
    }
}

/// One field of a theme dialog: the label with its counter (`count` of `max`) at the end edge, the input (a 1 px destructive border while
/// `error` holds a text) and the error line under it. The marks are `<prefix>-label-<field>`, `<prefix>-counter-<field>`,
/// `<prefix>-<field>` and `<prefix>-error-<field>`: the Create and Edit Theme dialogs share this block.
#[allow(
    clippy::too_many_arguments,
    reason = "one flat call per field reads better than a spec struct for the eight values of a field"
)]
pub(super) fn field_block(
    prefix: &'static str,
    field: Field,
    label: &'static str,
    max: usize,
    count: usize,
    error: Option<SharedString>,
    input: AnyElement,
    cx: &App,
) -> Div {
    let colors = cx.theme();
    let (muted, danger) = (colors.muted_foreground, colors.danger);
    let slug = field.slug();
    let invalid = error.is_some();
    v_flex()
        .w_full()
        .gap_1()
        .child(
            theme::row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .debug_selector(move || format!("{prefix}-label-{slug}"))
                        .min_w_0()
                        .text_sm()
                        .child(tr(label)),
                )
                .child(
                    div()
                        .debug_selector(move || format!("{prefix}-counter-{slug}"))
                        .flex_none()
                        .text_xs()
                        .text_color(if count > max { danger } else { muted })
                        .child(format!("{count}/{max}")),
                ),
        )
        .child(
            div()
                .debug_selector(move || format!("{prefix}-{slug}"))
                .w_full()
                .rounded_md()
                .border_1()
                .border_color(if invalid { danger } else { hsla(0., 0., 0., 0.) })
                .child(input),
        )
        .when_some(error, |column, text| {
            column.child(error_line(text, format!("{prefix}-error-{slug}"), cx))
        })
}

/// An error line: the icon, then the text.
pub(super) fn error_line(text: SharedString, selector: String, cx: &App) -> Div {
    let danger = cx.theme().danger;
    theme::row()
        .debug_selector(move || selector)
        .gap_1()
        .items_start()
        .text_xs()
        .child(
            div()
                .flex_none()
                .mt(px(1.))
                .text_color(danger)
                .child(Icon::new(IconName::CircleAlert).with_size(px(12.))),
        )
        .child(div().flex_1().min_w_0().whitespace_normal().text_start().child(text))
}

impl CreateDialog {
    /// The error text of a field.
    fn error_text(&self, field: Field) -> SharedString {
        match field {
            Field::Source => match self.step {
                CreateStep::Form(WallpaperType::YouTube) => tr(error_key(FieldError::YouTube)),
                CreateStep::Form(kind) => tr(error_key(source_error(kind))),
                CreateStep::Types => tr(error_key(FieldError::Source)),
            },
            Field::Thumbnail => tr("Portal.ThemeCreate.ThemeThumbnail.Hint"),
            Field::Preview => tr("Portal.ThemeCreate.ThemePreview.Hint"),
            Field::Title => tr(error_key(FieldError::Title)),
            Field::Description => tr(error_key(FieldError::Description)),
            Field::Author => tr(error_key(FieldError::Author)),
            Field::Contact => tr(error_key(FieldError::Contact)),
            Field::Tags => tr(error_key(FieldError::Tags)),
            Field::Arguments => tr(error_key(FieldError::Arguments)),
        }
    }

    /// One field of the create form: [`field_block`] with the error of this dialog.
    fn block(&self, field: Field, label: &'static str, max: usize, input: AnyElement, cx: &App) -> Div {
        let values = self.values(cx);
        let count = author::length(match field {
            Field::Source => &values.source,
            Field::Title => &values.title,
            Field::Description => &values.description,
            Field::Author => &values.author,
            Field::Contact => &values.contact,
            Field::Tags => &values.tags,
            Field::Arguments => &values.arguments,
            Field::Thumbnail | Field::Preview => "",
        });
        let error = self.errors.contains(&field).then(|| self.error_text(field));
        field_block("create", field, label, max, count, error, input, cx)
    }

    /// The input of a one-line field.
    fn line(&self, field: Field, state: &Entity<InputState>) -> AnyElement {
        let invalid = self.errors.contains(&field);
        Input::new(state)
            .bordered(!invalid)
            .disabled(self.creating.is_some())
            .into_any_element()
    }

    /// A picker: the label, the tile with the picker button and Remove File, and the note or the chosen file.
    fn picker(&self, which: Pick, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme();
        let (muted, secondary) = (colors.muted_foreground, colors.secondary);
        let (field, label, button, note, chosen) = match which {
            Pick::Thumbnail => (
                Field::Thumbnail,
                "Portal.ThemeCreate.ThemeThumbnail",
                "Portal.ThemeCreate.ThemeThumbnail.Title",
                "Portal.ThemeCreate.CoverNote",
                self.thumbnail.clone(),
            ),
            Pick::Preview => (
                Field::Preview,
                "Portal.ThemeCreate.ThemePreview",
                "Portal.ThemeCreate.ThemePreview.Title",
                // A Gif theme without a picked preview gets a smaller copy of its GIF, a Video theme a short one made from the
                // video (D-26).
                match self.step {
                    CreateStep::Form(WallpaperType::Gif) => "Portal.ThemeCreate.PreviewNote.Gif",
                    CreateStep::Form(WallpaperType::Video) => "Portal.ThemeCreate.PreviewNote.Video",
                    _ => "Portal.ThemeCreate.PreviewNote.Default",
                },
                self.preview.clone(),
            ),
        };
        let slug = field.slug();
        let busy = self.creating.is_some();
        let name = chosen.as_deref().map(|path| {
            let file = std::path::Path::new(path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(path);
            theme::own_direction(&middle_ellipsis(file))
        });
        v_flex()
            .w(px(COLUMN_WIDTH))
            .gap_1()
            .child(
                div()
                    .debug_selector(move || format!("create-label-{slug}"))
                    .text_sm()
                    .child(tr(label)),
            )
            .child(
                theme::row()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .debug_selector(move || format!("create-tile-{slug}"))
                            .flex_none()
                            .w(px(PICK_TILE.0))
                            .h(px(PICK_TILE.1))
                            .rounded(px(6.))
                            .bg(secondary)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(muted)
                            .child(Icon::new(IconName::Image).with_size(px(24.))),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .items_start()
                            .child(
                                div().debug_selector(move || format!("create-pick-{slug}")).child(
                                    Button::new(format!("create-pick-{slug}"))
                                        .outline()
                                        .small()
                                        .label(tr(button))
                                        .disabled(busy)
                                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                            this.pick(which, window, cx);
                                        })),
                                ),
                            )
                            .when(chosen.is_some(), |column| {
                                column.child(
                                    div().debug_selector(move || format!("create-remove-{slug}")).child(
                                        Button::new(format!("create-remove-{slug}"))
                                            .ghost()
                                            .small()
                                            .icon(IconName::X)
                                            .label(tr("Portal.ThemeCreate.Remove"))
                                            .disabled(busy)
                                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                this.remove_pick(which, cx);
                                            })),
                                    ),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .debug_selector(move || format!("create-note-{slug}"))
                    .text_xs()
                    .text_color(muted)
                    .whitespace_normal()
                    .text_start()
                    .child(name.unwrap_or_else(|| tr(note))),
            )
            .when(self.errors.contains(&field), |column| {
                column.child(error_line(self.error_text(field), format!("create-error-{slug}"), cx))
            })
    }

    /// The drop zone of a theme whose source is a file (UI-SPEC: 592 x 96, 8 px radius, dashed 1 px muted border, `Upload` 24 px, the
    /// legacy drop text; with a file chosen: its name, size and Remove File). The zone is a button that opens the picker and takes
    /// one file dropped onto it; the border turns accent and 2 px while a drag is over it.
    fn drop_zone(&self, kind: WallpaperType, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme();
        let (muted, accent, danger) = (colors.muted_foreground, colors.primary, colors.danger);
        let busy = self.creating.is_some();
        let invalid = self.errors.contains(&Field::Source);
        let key = type_key(kind);
        let chosen = self.source_file.as_deref().map(|path| {
            let file = std::path::Path::new(path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(path);
            theme::own_direction(&middle_ellipsis(file))
        });
        let size = self.source_size.map(super::review::size_text);
        let label = match (&chosen, size) {
            (Some(name), Some(size)) => v_flex()
                .gap_1()
                .child(
                    div()
                        .debug_selector(|| "create-drop-name".to_string())
                        .text_sm()
                        .child(name.clone()),
                )
                .child(
                    div()
                        .debug_selector(|| "create-drop-size".to_string())
                        .text_xs()
                        .text_color(muted)
                        .child(size),
                )
                .into_any_element(),
            (Some(name), None) => div()
                .debug_selector(|| "create-drop-name".to_string())
                .text_sm()
                .child(name.clone())
                .into_any_element(),
            (None, _) => div()
                .debug_selector(|| "create-drop-text".to_string())
                .text_sm()
                .text_color(muted)
                .child(tr(&format!("Portal.ThemeCreate.DragDrop.{key}")))
                .into_any_element(),
        };
        let zone = theme::row()
            .debug_selector(|| "create-drop".to_string())
            .w(px(DROP_ZONE.0))
            .h(px(DROP_ZONE.1))
            .rounded(px(8.))
            .border_1()
            .border_dashed()
            .border_color(if invalid { danger } else { muted })
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_2().border_color(accent))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| this.dropped(paths, window, cx)))
            .child(
                div()
                    .debug_selector(|| "create-drop-pick".to_string())
                    .flex_1()
                    .h_full()
                    .child(
                        Button::new("create-drop-pick")
                            .ghost()
                            .w_full()
                            .h_full()
                            .disabled(busy)
                            .track_focus(&self.drop_focus)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.pick_source(window, cx)))
                            .child(
                                theme::row()
                                    .gap_3()
                                    .items_center()
                                    .justify_center()
                                    .child(Icon::new(IconName::Upload).with_size(px(24.)).text_color(muted))
                                    .child(label),
                            ),
                    ),
            )
            .when(chosen.is_some(), |zone| {
                zone.child(
                    div()
                        .debug_selector(|| "create-remove-source".to_string())
                        .flex_none()
                        .px_2()
                        .child(
                            Button::new("create-remove-source")
                                .ghost()
                                .small()
                                .icon(IconName::X)
                                .label(tr("Portal.ThemeCreate.Remove"))
                                .disabled(busy)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.remove_source(cx))),
                        ),
                )
            });
        v_flex().w_full().gap_1().child(zone).when(invalid, |column| {
            column.child(error_line(
                self.error_text(Field::Source),
                "create-error-source".to_string(),
                cx,
            ))
        })
    }

    /// The source of a Web or Application theme: a picker button with the chosen path and Remove File (UI-SPEC: "an HTML picker
    /// button with the chosen path"), and the error line. The folder guard's panel follows it.
    fn path_picker(&self, kind: WallpaperType, cx: &mut Context<Self>) -> Div {
        let colors = cx.theme();
        let muted = colors.muted_foreground;
        let busy = self.creating.is_some();
        let chosen = self.source_file.clone();
        let button = Button::new("create-source-pick")
            .outline()
            .small()
            .icon(IconName::FolderOpen)
            .label(tr(&source_title_key(kind)))
            .disabled(busy)
            .track_focus(&self.drop_focus)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.pick_source(window, cx)));
        v_flex()
            .w_full()
            .gap_1()
            .child(
                theme::row()
                    .gap_2()
                    .items_center()
                    .child(div().debug_selector(|| "create-source-pick".to_string()).child(button))
                    .when(chosen.is_some(), |row| {
                        row.child(
                            div().debug_selector(|| "create-remove-source".to_string()).child(
                                Button::new("create-remove-source")
                                    .ghost()
                                    .small()
                                    .icon(IconName::X)
                                    .label(tr("Portal.ThemeCreate.Remove"))
                                    .disabled(busy)
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.remove_source(cx))),
                            ),
                        )
                    }),
            )
            .children(chosen.map(|path| {
                div()
                    .debug_selector(|| "create-source-path".to_string())
                    .min_w_0()
                    .text_xs()
                    .text_color(muted)
                    .whitespace_normal()
                    .text_start()
                    .child(theme::own_direction(&path))
            }))
            .when(self.errors.contains(&Field::Source), |column| {
                column.child(error_line(
                    self.error_text(Field::Source),
                    "create-error-source".to_string(),
                    cx,
                ))
            })
    }

    /// The folder guard's panel (UI-SPEC: a secondary-surface panel, 8 px radius, 16 px padding, a 16 px icon and Label text):
    /// scanning with a Spinner, ready (`Info`), large (warning, `TriangleAlert`) or refused (destructive, `CircleAlert`).
    fn guard_panel(&self, cx: &mut Context<Self>) -> Option<Div> {
        let view = self.guard?;
        let colors = cx.theme();
        let (secondary, danger, muted) = (colors.secondary, colors.danger, colors.muted_foreground);
        let warning = theme::warning_colors(cx);
        let folder = self.guard_folder();
        let (icon, text, border, tone) = match view {
            GuardView::Scanning => (
                Spinner::new().with_size(px(16.)).into_any_element(),
                tr_with("Portal.ThemeCreate.Guard.Scanning", &[("path", &folder)]),
                hsla(0., 0., 0., 0.),
                muted,
            ),
            GuardView::Answer(GuardOutcome::Ready { files, bytes }) => (
                Icon::new(IconName::Info).with_size(px(16.)).into_any_element(),
                tr_with(
                    "Portal.ThemeCreate.Guard.Ready",
                    &[("path", &folder), ("details", &guard_details(files, bytes))],
                ),
                hsla(0., 0., 0., 0.),
                muted,
            ),
            GuardView::Answer(GuardOutcome::Large { files, bytes }) => (
                Icon::new(IconName::TriangleAlert).with_size(px(16.)).into_any_element(),
                tr_with(
                    "Portal.ThemeCreate.Guard.Large",
                    &[("details", &guard_details(files, bytes))],
                ),
                warning.border,
                warning.icon,
            ),
            GuardView::Answer(GuardOutcome::Refused(refusal)) => (
                Icon::new(IconName::CircleAlert).with_size(px(16.)).into_any_element(),
                guard_refused_text(refusal, &folder, std::env::consts::OS),
                danger,
                danger,
            ),
            GuardView::Unreadable => (
                Icon::new(IconName::CircleAlert).with_size(px(16.)).into_any_element(),
                tr("Portal.ThemeCreate.Access.Message"),
                danger,
                danger,
            ),
        };
        let fill = if matches!(view, GuardView::Answer(GuardOutcome::Large { .. })) {
            warning.background
        } else {
            secondary
        };
        Some(
            theme::row()
                .debug_selector(|| "create-guard".to_string())
                .w_full()
                .gap_3()
                .items_start()
                .p_4()
                .rounded(px(8.))
                .border_1()
                .border_color(border)
                .bg(fill)
                .child(div().flex_none().mt(px(1.)).text_color(tone).child(icon))
                .child(
                    div()
                        .debug_selector(|| "create-guard-text".to_string())
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .whitespace_normal()
                        .text_start()
                        .child(theme::own_direction(&text)),
                ),
        )
    }

    /// Step 1: the tiles.
    fn types(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme();
        let (muted, secondary) = (colors.muted_foreground, colors.secondary);
        let tiles = TILES.iter().enumerate().map(|(position, (kind, icon))| {
            let (kind, icon) = (*kind, *icon);
            let key = type_key(kind);
            let tile = Button::new(SharedString::from(format!("create-type-{key}")))
                .ghost()
                .w_full()
                .h_full()
                .rounded(px(8.))
                .bg(secondary)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.enter(kind, None, window, cx);
                }))
                .child(
                    v_flex()
                        .w_full()
                        .gap_1()
                        .items_start()
                        .text_start()
                        .whitespace_normal()
                        .child(Icon::new(icon).with_size(px(24.)))
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .child(tr(&format!("Portal.ThemeCreate.{key}"))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .line_clamp(2)
                                .child(tr(&format!("Portal.ThemeCreate.{key}.Description"))),
                        ),
                );
            let tile = if position == 0 {
                tile.track_focus(&self.tile_focus)
            } else {
                tile
            };
            div()
                .debug_selector(move || format!("create-tile-{key}"))
                .flex_none()
                .w(px(TILE_SIZE.0))
                .h(px(TILE_SIZE.1))
                .child(tile)
        });
        body(
            window,
            [theme::row()
                .debug_selector(|| "create-tiles".to_string())
                .flex_wrap()
                .gap_4()
                .children(tiles)
                .into_any_element()],
        )
        .into_any_element()
    }

    /// Step 2: the form.
    fn form(&self, kind: WallpaperType, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = cx.theme();
        let (muted, danger) = (colors.muted_foreground, colors.danger);
        let busy = self.creating.is_some();
        let description = {
            let invalid = self.errors.contains(&Field::Description);
            Textarea::new(&self.description)
                .h(px(DESCRIPTION_HEIGHT))
                .bordered(!invalid)
                .disabled(busy)
                .into_any_element()
        };
        let source_label = match kind {
            WallpaperType::YouTube | WallpaperType::Url => "Portal.ThemeCreate.ThemeUrl",
            WallpaperType::Gif | WallpaperType::Web | WallpaperType::Video | WallpaperType::Application => {
                "Portal.ThemeCreate.ThemeUrl"
            }
        };
        let status = self.creating.map(|key| {
            div()
                .debug_selector(|| "create-stage".to_string())
                .text_xs()
                .text_color(muted)
                .text_start()
                .child(tr(key))
        });
        let failed = (self.lost || self.failure.is_some()).then(|| {
            let line = if self.lost {
                tr("Portal.Connection.Lost")
            } else {
                self.failure
                    .map(|failure| {
                        tr_with(
                            "Portal.ThemeCreate.Failed",
                            &[("reason", reason(failure, &self.guard_folder()).as_ref())],
                        )
                    })
                    .unwrap_or_default()
            };
            theme::row()
                .debug_selector(|| "create-failed".to_string())
                .gap_1()
                .items_start()
                .text_xs()
                .child(
                    div()
                        .flex_none()
                        .mt(px(1.))
                        .text_color(danger)
                        .child(Icon::new(IconName::CircleAlert).with_size(px(12.))),
                )
                .child(div().flex_1().min_w_0().whitespace_normal().text_start().child(line))
        });
        body(
            window,
            [v_flex()
                .debug_selector(|| "create-form".to_string())
                .w_full()
                .gap_4()
                .child(if is_folder_source(kind) {
                    v_flex()
                        .w_full()
                        .gap_2()
                        .child(self.path_picker(kind, cx))
                        .children(self.guard_panel(cx))
                } else if source_extensions(kind).is_some() {
                    self.drop_zone(kind, cx)
                } else {
                    self.block(
                        Field::Source,
                        source_label,
                        SOURCE_MAX,
                        self.line(Field::Source, &self.source),
                        cx,
                    )
                })
                .child(
                    theme::row()
                        .w_full()
                        .gap_4()
                        .items_start()
                        .child(self.picker(Pick::Thumbnail, cx))
                        .child(self.picker(Pick::Preview, cx)),
                )
                .child(self.block(
                    Field::Title,
                    "Portal.ThemeCreate.ThemeTitle",
                    TITLE_MAX,
                    self.line(Field::Title, &self.title),
                    cx,
                ))
                .child(self.block(
                    Field::Description,
                    "Portal.ThemeCreate.ThemeDescription",
                    DESCRIPTION_MAX,
                    description,
                    cx,
                ))
                .child(
                    theme::row()
                        .w_full()
                        .gap_4()
                        .items_start()
                        .child(div().w(px(COLUMN_WIDTH)).child(self.block(
                            Field::Author,
                            "Portal.ThemeCreate.ThemeAuthor",
                            AUTHOR_MAX,
                            self.line(Field::Author, &self.author),
                            cx,
                        )))
                        .child(div().w(px(COLUMN_WIDTH)).child(self.block(
                            Field::Contact,
                            "Portal.ThemeCreate.ThemeContact",
                            CONTACT_MAX,
                            self.line(Field::Contact, &self.contact),
                            cx,
                        ))),
                )
                .child(self.block(
                    Field::Tags,
                    "Portal.ThemeCreate.ThemeTags",
                    TAGS_TEXT_MAX,
                    self.line(Field::Tags, &self.tags),
                    cx,
                ))
                .when(kind == WallpaperType::Application, |form| {
                    form.child(self.block(
                        Field::Arguments,
                        "Portal.ThemeCreate.ThemeArguments",
                        ARGUMENTS_MAX,
                        self.line(Field::Arguments, &self.arguments),
                        cx,
                    ))
                })
                .children(status)
                .children(failed)
                .into_any_element()],
        )
        .into_any_element()
    }
}

impl Render for CreateDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.step {
            CreateStep::Types => self.types(window, cx),
            CreateStep::Form(kind) => self.form(kind, window, cx),
        }
    }
}

/// The title row: Create Theme, with Back at the start edge on step 2.
pub struct CreateTitle {
    form: Entity<CreateDialog>,
    _observation: Subscription,
}

impl CreateTitle {
    fn new(form: Entity<CreateDialog>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&form, |_, _, cx| cx.notify());
        Self {
            form,
            _observation: observation,
        }
    }
}

impl Render for CreateTitle {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (step, creating) = {
            let form = self.form.read(cx);
            (form.step(), form.creating())
        };
        let form = self.form.clone();
        let tip = tr("Portal.ThemeCreate.Back");
        theme::row()
            .gap_2()
            .items_center()
            .when(step != CreateStep::Types, |row| {
                row.child(
                    div().debug_selector(|| "create-back".to_string()).flex_none().child(
                        Button::new("create-back")
                            .ghost()
                            .icon(theme::flip_icon(IconName::ArrowLeft))
                            .tooltip(tip.clone()) // tooltip: Portal.ThemeCreate.Back
                            .accessibility_label(tip)
                            .disabled(creating)
                            .on_click(move |_, window, cx| form.update(cx, |form, cx| form.back(window, cx))),
                    ),
                )
            })
            .child(
                div()
                    .debug_selector(|| "create-heading".to_string())
                    .min_w_0()
                    .child(tr("Portal.ThemeCreate.Title")),
            )
    }
}

/// The footer: Close, and on step 2 Create Theme. It follows the form.
pub struct CreateFooter {
    form: Entity<CreateDialog>,
    _observation: Subscription,
}

impl CreateFooter {
    fn new(form: Entity<CreateDialog>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&form, |_, _, cx| cx.notify());
        Self {
            form,
            _observation: observation,
        }
    }
}

impl Render for CreateFooter {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (step, creating, stopping, focus, blocked) = {
            let form = self.form.read(cx);
            (
                form.step(),
                form.creating(),
                form.stopping(),
                form.create_focus.clone(),
                // A refused folder and a link that is down both keep Create Theme from sending.
                form.guard_blocks() || !form.connected(),
            )
        };
        let stop_form = self.form.clone();
        let accent = cx.theme().primary_foreground;
        let (close_form, submit_form) = (self.form.clone(), self.form.clone());
        let close = div().debug_selector(|| "create-close".to_string()).child({
            let button = Button::new("create-close")
                .label(tr("Portal.ThemeCreate.Close"))
                .disabled(creating)
                .on_click(move |_, window, cx| {
                    if close_form.read(cx).creating() {
                        return;
                    }
                    cx.set_global(Open(None));
                    window.close_dialog(cx);
                });
            if step == CreateStep::Types {
                button.primary()
            } else {
                button.outline()
            }
        });
        let mut actions = footer().child(close);
        if creating {
            // Stop Creating (outline) while a create runs, beside the disabled "Creating Theme…".
            actions = actions.child(
                div().debug_selector(|| "create-stop".to_string()).child(
                    Button::new("create-stop")
                        .outline()
                        .label(tr("Portal.ThemeCreate.Stop"))
                        .disabled(stopping)
                        .on_click(move |_, _, cx| stop_form.update(cx, |form, cx| form.stop(cx))),
                ),
            );
        }
        if step != CreateStep::Types {
            let label = if creating {
                theme::row()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().with_size(px(16.)).color(accent))
                    .child(tr("Portal.ThemeCreate.Creating"))
                    .into_any_element()
            } else {
                tr("Portal.ThemeCreate.Create").into_any_element()
            };
            actions = actions.child(
                div().debug_selector(|| "create-submit".to_string()).child(
                    Button::new("create-submit")
                        .primary()
                        .child(label)
                        .disabled(creating || blocked)
                        .track_focus(&focus)
                        .on_click(move |_, window, cx| {
                            submit_form.update(cx, |form, cx| form.submit(window, cx));
                        }),
                ),
            );
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crossbeam_channel::Receiver;
    use gpui_kit::base::Root;
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::{
        AppContext as _, Bounds, Context, IntoElement, Modifiers, Pixels, Render, TestAppContext, VisualTestContext,
        Window, div, px, size,
    };
    use sucrose_core::{
        author::FieldError,
        language::{Language, Source},
        theme::WallpaperType,
    };
    use sucrose_ipc::portal::{CreateFailure, CreateStageView, PortalRequest};

    use sucrose_core::guard::{GuardOutcome, GuardRefusal};

    use gpui_kit::assets::IconName;

    use super::{
        CreateStep, Field, GuardView, Pick, TILES, Values, field_invalid, invalid_fields, on_stage, open_create,
        open_form, prefill, prefill_contact, prefill_name,
    };
    use crate::{
        i18n::{self, test_log},
        ipc::ServiceLink,
        theme,
    };

    /// A window in the language of `code` that holds nothing; the dialog opens over it.
    fn window<'a>(
        code: &str,
        cx: &'a mut TestAppContext,
    ) -> (&'a mut VisualTestContext, ServiceLink, Receiver<PortalRequest>) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| {
            let language = Language::from_code(code).expect("one of the 25 languages");
            i18n::apply_language(language, Source::Settings, cx);
        });
        let (link, requests) = ServiceLink::recording();
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(1000.), px(900.)));
        (window, link, requests)
    }

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn draw(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.executor().advance_clock(std::time::Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    fn dialog_open(window: &mut VisualTestContext) -> bool {
        draw(window);
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    fn has(window: &mut VisualTestContext, name: &'static str) -> bool {
        window.debug_bounds(name).is_some()
    }

    fn bounds(window: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
        window
            .debug_bounds(name)
            .unwrap_or_else(|| panic!("the window has {name}"))
    }

    fn click(window: &mut VisualTestContext, name: &'static str) {
        let at = bounds(window, name).center();
        window.simulate_click(at, Modifiers::none());
        draw(window);
    }

    fn open(window: &mut VisualTestContext, link: &ServiceLink) {
        let link = link.clone();
        window.update(|window, cx| open_create(link, window, cx));
        draw(window);
    }

    fn form(window: &mut VisualTestContext) -> gpui_kit::Entity<super::CreateDialog> {
        window.update(|_, cx| open_form(cx)).expect("the dialog is open")
    }

    /// Opens the dialog and chooses the tile of `kind`.
    fn open_form_of(window: &mut VisualTestContext, link: &ServiceLink, tile: &'static str) {
        open(window, link);
        click(window, tile);
    }

    fn set(window: &mut VisualTestContext, field: Field, text: &str) {
        let form = form(window);
        window.update(|window, cx| form.update(cx, |form, cx| form.set_text(field, text, window, cx)));
        draw(window);
    }

    fn fill_valid(window: &mut VisualTestContext) {
        for (field, text) in [
            (Field::Source, "https://example.com/page"),
            (Field::Title, "My Theme"),
            (Field::Description, "A description"),
            (Field::Author, "An Author"),
            (Field::Contact, "author@example.com"),
            (Field::Tags, "one, two"),
        ] {
            set(window, field, text);
        }
    }

    fn values(window: &mut VisualTestContext) -> Values {
        let form = form(window);
        window.update(|_, cx| form.read(cx).values(cx))
    }

    fn requests_of(requests: &Receiver<PortalRequest>) -> Vec<PortalRequest> {
        requests.try_iter().collect()
    }

    fn stage(window: &mut VisualTestContext, stage: CreateStageView) -> bool {
        let reload = window.update(|window, cx| on_stage(stage, window, cx));
        draw(window);
        reload
    }

    fn drawn(log: &[(String, String)], key: &str) -> Option<String> {
        log.iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, text)| text.clone())
    }

    fn good() -> Values {
        Values {
            source: "https://example.com/page".to_owned(),
            title: "Title".to_owned(),
            description: "Description".to_owned(),
            author: "Author".to_owned(),
            contact: "author@example.com".to_owned(),
            tags: "one, two".to_owned(),
            arguments: String::new(),
        }
    }

    #[test]
    fn create_the_rules_refuse_what_the_author_rules_refuse() {
        for kind in [WallpaperType::Url, WallpaperType::YouTube] {
            let mut values = good();
            if kind == WallpaperType::YouTube {
                values.source = "https://www.youtube.com/watch?v=aaaaaaaaaaa".to_owned();
            }
            assert!(invalid_fields(kind, &values).is_empty(), "{kind:?}: a good form passes");
            for (field, bad) in [
                (Field::Source, "not an address"),
                (Field::Title, ""),
                (Field::Description, ""),
                (Field::Author, ""),
                (Field::Contact, "not a contact"),
                (Field::Tags, "a,b,c,d,e,f"),
            ] {
                let mut values = values.clone();
                match field {
                    Field::Source => values.source = bad.to_owned(),
                    Field::Title => values.title = bad.to_owned(),
                    Field::Description => values.description = bad.to_owned(),
                    Field::Author => values.author = bad.to_owned(),
                    Field::Contact => values.contact = bad.to_owned(),
                    Field::Tags => values.tags = bad.to_owned(),
                    Field::Arguments => unreachable!("not in this list"),
                    Field::Thumbnail | Field::Preview => unreachable!("not typed"),
                }
                assert_eq!(
                    invalid_fields(kind, &values),
                    [field].into_iter().collect(),
                    "{kind:?}: only {field:?} is refused"
                );
                assert!(field_invalid(kind, &values, field));
            }
            // The limit is the author rule's: 50 pass, 51 do not.
            let mut at_limit = values.clone();
            at_limit.title = "t".repeat(50);
            assert!(!field_invalid(kind, &at_limit, Field::Title));
            at_limit.title = "t".repeat(51);
            assert!(field_invalid(kind, &at_limit, Field::Title));
        }
        // A bad YouTube address is not a bad Url.
        let youtube = Values {
            source: "https://example.com/".to_owned(),
            ..good()
        };
        assert!(field_invalid(WallpaperType::YouTube, &youtube, Field::Source));
        assert!(!field_invalid(WallpaperType::Url, &youtube, Field::Source));
        assert_eq!(
            super::Field::of_error(FieldError::YouTube),
            Some(Field::Source),
            "the service's refusal of an address is the address field"
        );
    }

    #[test]
    fn create_contact_prefill_follows_the_legacy_forms() {
        assert_eq!(prefill_contact("Some", true), "some@example.com");
        assert_eq!(prefill_contact("Some", false), "https://some.example.com");
        assert!(super::cut("abcdef", 3) == "abc" && super::cut("\u{1F600}\u{1F600}", 3) == "\u{1F600}");
    }

    #[test]
    fn create_the_arguments_are_checked_for_an_application_only() {
        let mut values = good();
        values.source = "C:\\Tools\\tool.exe".to_owned();
        values.arguments = "a".repeat(250);
        assert!(
            invalid_fields(WallpaperType::Application, &values).is_empty(),
            "250 pass"
        );
        values.arguments = "a".repeat(251);
        assert_eq!(
            invalid_fields(WallpaperType::Application, &values),
            [Field::Arguments].into_iter().collect(),
            "251 do not"
        );
        for kind in [WallpaperType::Url, WallpaperType::Web, WallpaperType::Video] {
            assert!(
                !field_invalid(kind, &values, Field::Arguments),
                "{kind:?} has no arguments"
            );
        }
        assert_eq!(Field::of_error(FieldError::Arguments), Some(Field::Arguments));
    }

    #[gpui_kit::test]
    fn create_tiles_are_the_six_in_the_legacy_order(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        test_log::start();
        open(window, &link);
        let log = test_log::take();
        let kinds = [
            WallpaperType::Gif,
            WallpaperType::Url,
            WallpaperType::Web,
            WallpaperType::Video,
            WallpaperType::YouTube,
            WallpaperType::Application,
        ];
        assert_eq!(TILES.map(|(kind, _)| kind), kinds);
        assert_eq!(
            TILES.map(|(_, icon)| icon),
            [
                IconName::Image,
                IconName::Link,
                IconName::Globe,
                IconName::Video,
                IconName::SquarePlay,
                IconName::AppWindow,
            ],
            "the icons of the UI-SPEC (the pinned set has no brand icon for YouTube)"
        );
        let tiles = kinds.map(|kind| {
            bounds(
                window,
                Box::leak(format!("create-tile-{}", super::type_key(kind)).into_boxed_str()),
            )
        });
        for tile in tiles {
            assert!((f32::from(tile.size.width) - 184.).abs() < 0.5, "{tile:?} is 184 wide");
            assert!((f32::from(tile.size.height) - 96.).abs() < 0.5, "{tile:?} is 96 high");
        }
        // Three to a row: Gif, Url and Web, then Video, YouTube and Application, in the order of the legacy dialog.
        for row in [&tiles[..3], &tiles[3..]] {
            assert!(
                row[0].right() <= row[1].left() && row[1].right() <= row[2].left(),
                "left to right: {row:?}"
            );
            assert!((row[0].top() - row[2].top()).abs() < px(0.5), "one row: {row:?}");
        }
        assert!(tiles[0].bottom() <= tiles[3].top(), "the second row is below the first");
        assert!((tiles[0].left() - tiles[3].left()).abs() < px(0.5));
        let position = |key: &str| log.iter().position(|(name, _)| name == key);
        for pair in kinds.windows(2) {
            let (first, second) = (super::type_key(pair[0]), super::type_key(pair[1]));
            assert!(
                position(&format!("Portal.ThemeCreate.{first}")) < position(&format!("Portal.ThemeCreate.{second}")),
                "{first} before {second}"
            );
        }
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Web").as_deref(),
            Some("Web Theme"),
            "the legacy names of the two new tiles"
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Application").as_deref(),
            Some("Application Theme")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Application.Description").as_deref(),
            Some("Create your own theme in Application format.")
        );
    }

    #[gpui_kit::test]
    fn create_application_has_arguments_with_its_counter_and_others_do_not(cx: &mut TestAppContext) {
        let scratch = Scratch::new("application");
        let program = scratch.site("Tool Folder", "Tool.EXE");
        let (window, link, requests) = window("EN", cx);
        for tile in ["Url", "Web", "Gif", "Video", "YouTube"] {
            open_form_of(window, &link, Box::leak(format!("create-tile-{tile}").into_boxed_str()));
            assert!(
                !has(window, "create-arguments") && !has(window, "create-counter-arguments"),
                "{tile} has no arguments field"
            );
            click(window, "create-back");
        }

        test_log::start();
        click(window, "create-tile-Application");
        let log = test_log::take();
        assert_eq!(
            form(window).read_with(window, |form, _| form.step()),
            CreateStep::Form(WallpaperType::Application)
        );
        assert!(has(window, "create-arguments"), "an Application theme has the field");
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.ThemeArguments").as_deref(),
            Some("Arguments")
        );
        assert_eq!(
            &*i18n::tr("Portal.ThemeCreate.ThemeArguments.Hint"),
            "Please enter valid application arguments"
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.ApplicationSource.Title").as_deref(),
            Some("Select Application File")
        );
        assert!(has(window, "create-source-pick") && !has(window, "create-drop"));
        let counter = bounds(window, "create-counter-arguments");
        let tags = bounds(window, "create-counter-tags");
        assert!(
            counter.top() > tags.top(),
            "the field follows Tags: {counter:?} {tags:?}"
        );

        // Another extension is refused, a program (any case) and an installer are kept and their folder is counted.
        choose(window, &scratch.0.join("readme.txt"));
        draw(window);
        assert!(has(window, "create-error-source") && guard_of(window).is_none());
        choose(window, &program);
        draw(window);
        assert!(matches!(
            guard_of(window),
            Some(GuardView::Answer(GuardOutcome::Ready { files: 2, .. }))
        ));
        for (field, value) in [
            (Field::Title, "My Tool"),
            (Field::Description, "A description"),
            (Field::Tags, "one"),
            (Field::Arguments, "--window --quiet"),
        ] {
            set(window, field, value);
        }
        draw(window);
        assert_eq!(values(window).arguments, "--window --quiet");
        assert!(has(window, "create-counter-arguments"));

        // The field refuses an edit past 250 characters, as the legacy text box did (the rule itself is tested above).
        set(window, Field::Arguments, &"a".repeat(251));
        assert_eq!(values(window).arguments, "--window --quiet");
        click(window, "create-submit");
        let sent = requests_of(&requests);
        let [PortalRequest::CreateTheme(view)] = sent.as_slice() else {
            panic!("one CreateTheme: {sent:?}");
        };
        assert_eq!(view.kind, WallpaperType::Application);
        assert_eq!(view.source, program.to_string_lossy());
        assert_eq!(view.arguments.as_deref(), Some("--window --quiet"));

        // Empty arguments are sent as none.
        stage(window, CreateStageView::Failed(CreateFailure::Library));
        set(window, Field::Arguments, "");
        click(window, "create-submit");
        let sent = requests_of(&requests);
        let [PortalRequest::CreateTheme(view)] = sent.as_slice() else {
            panic!("one CreateTheme: {sent:?}");
        };
        assert_eq!(view.arguments, None);
    }

    #[gpui_kit::test]
    fn the_guard_names_the_macos_folders(cx: &mut TestAppContext) {
        cx.update(|cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        let reason = |refusal, os| i18n::tr(super::guard_reason_key(refusal, os)).to_string();
        for (refusal, mac, windows) in [
            (
                GuardRefusal::ProgramFiles,
                "it is the Applications folder",
                "it is a Program Files folder",
            ),
            (
                GuardRefusal::Windows,
                "it is a macOS system folder",
                "it is the Windows folder",
            ),
        ] {
            assert_eq!(reason(refusal, "macos"), mac);
            assert_eq!(reason(refusal, "windows"), windows);
            assert_eq!(reason(refusal, "linux"), windows);
            let sentence = super::guard_refused_text(refusal, "A Folder", "macos");
            assert!(sentence.contains(mac), "{sentence}");
        }
        // Every other reason is the same on every OS.
        for refusal in [
            GuardRefusal::Drive,
            GuardRefusal::Profile,
            GuardRefusal::Desktop,
            GuardRefusal::Documents,
            GuardRefusal::Downloads,
            GuardRefusal::TooLarge { bytes: 2_147_483_649 },
            GuardRefusal::TooMany { files: 20_001 },
        ] {
            assert_eq!(
                super::guard_reason_key(refusal, "macos"),
                super::guard_reason_key(refusal, "windows"),
                "{refusal:?}"
            );
        }
    }

    #[gpui_kit::test]
    fn create_guard_texts_resolve_for_every_reason(cx: &mut TestAppContext) {
        cx.update(|cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        let refusals = [
            GuardRefusal::Drive,
            GuardRefusal::Profile,
            GuardRefusal::Desktop,
            GuardRefusal::Documents,
            GuardRefusal::Downloads,
            GuardRefusal::ProgramFiles,
            GuardRefusal::Windows,
            GuardRefusal::TooLarge { bytes: 2_147_483_649 },
            GuardRefusal::TooMany { files: 20_001 },
        ];
        let mut reasons = std::collections::BTreeSet::new();
        for refusal in refusals {
            let key = super::guard_reason_key(refusal, "windows");
            assert!(reasons.insert(key), "{key} belongs to one reason");
            let sentence = super::guard_refused_text(refusal, "A Folder", "windows");
            assert!(
                sentence.starts_with("Sucrose won't copy A Folder because it ")
                    && sentence.ends_with("Choose the file from a folder made for this wallpaper."),
                "{refusal:?}: {sentence}"
            );
            assert!(
                !sentence.contains("%{") && !sentence.contains("Portal.ThemeCreate"),
                "{refusal:?}: {sentence}"
            );
        }
        assert!(
            super::guard_refused_text(GuardRefusal::TooMany { files: 20_001 }, "F", "windows")
                .contains("it holds more than 20000 files (20001)")
        );
        assert!(
            super::guard_refused_text(GuardRefusal::TooLarge { bytes: 2_147_483_649 }, "F", "windows")
                .contains("it is larger than 2.0 GB (2.0 GB)")
        );
        // The panel's other texts fill their placeholders.
        for key in [
            "Portal.ThemeCreate.Guard.Scanning",
            "Portal.ThemeCreate.Guard.Ready",
            "Portal.ThemeCreate.Guard.Large",
            "Portal.ThemeCreate.Guard.Files",
            "Portal.ThemeCreate.Guard.Size",
        ] {
            let text = i18n::tr_with(
                key,
                &[
                    ("path", "A Folder"),
                    ("details", &super::guard_details(3, 2048)),
                    ("count", "3"),
                    ("size", "2.0 KB"),
                ],
            );
            assert!(!text.contains("%{") && text.as_ref() != key, "{key}: {text}");
        }
        assert_eq!(&*super::guard_details(3, 2048), "Files: 3. Size: 2.0 KB.");
    }

    #[gpui_kit::test]
    fn create_step_one_lists_the_url_and_youtube_tiles_in_the_legacy_order(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        test_log::start();
        open(window, &link);
        let log = test_log::take();

        assert!(dialog_open(window));
        assert_eq!(form(window).read_with(window, |form, _| form.step()), CreateStep::Types);
        assert_eq!(
            TILES.map(|(kind, _)| kind),
            [
                WallpaperType::Gif,
                WallpaperType::Url,
                WallpaperType::Web,
                WallpaperType::Video,
                WallpaperType::YouTube,
                WallpaperType::Application
            ],
            "every type has a tile"
        );
        let gif = bounds(window, "create-tile-Gif");
        let url = bounds(window, "create-tile-Url");
        let web = bounds(window, "create-tile-Web");
        let video = bounds(window, "create-tile-Video");
        let youtube = bounds(window, "create-tile-YouTube");
        for tile in [gif, url, web, video, youtube] {
            assert!((f32::from(tile.size.width) - 184.).abs() < 0.5, "{tile:?} is 184 wide");
            assert!((f32::from(tile.size.height) - 96.).abs() < 0.5, "{tile:?} is 96 high");
        }
        // Three tiles fit a row of the dialog: Gif, Url and Web, then Video and YouTube start the next row.
        assert!(
            gif.right() <= url.left() && url.right() <= web.left(),
            "Gif first, then Url, then Web: {gif:?} {url:?} {web:?}"
        );
        assert!(
            web.bottom() <= video.top()
                && (video.left() - gif.left()).abs() < px(0.5)
                && video.right() <= youtube.left(),
            "Video wraps to the start of the next row, YouTube follows it: {gif:?} {web:?} {video:?} {youtube:?}"
        );
        assert!(has(window, "create-tile-Application"), "the last tile");
        let position = |key: &str| log.iter().position(|(name, _)| name == key);
        assert!(position("Portal.ThemeCreate.Gif") < position("Portal.ThemeCreate.Url"));
        assert!(position("Portal.ThemeCreate.Url") < position("Portal.ThemeCreate.Web"));
        assert!(position("Portal.ThemeCreate.Web") < position("Portal.ThemeCreate.Video"));
        assert!(position("Portal.ThemeCreate.Video") < position("Portal.ThemeCreate.YouTube"));
        assert_eq!(drawn(&log, "Portal.ThemeCreate.Url").as_deref(), Some("Url Theme"));
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.YouTube.Description").as_deref(),
            Some("Create your own theme in YouTube format.")
        );
        assert!(!has(window, "create-back"), "step 1 has no Back");
        assert!(has(window, "create-close") && !has(window, "create-submit"));
        let handle = form(window).read_with(window, |form, _| form.tile_focus.clone());
        assert!(
            window.update(|window, cx| handle.contains_focused(window, cx)),
            "the first tile holds the focus when the dialog opens"
        );
    }

    #[gpui_kit::test]
    fn create_back_returns_to_the_tiles_and_keeps_nothing(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        assert_eq!(
            form(window).read_with(window, |form, _| form.step()),
            CreateStep::Form(WallpaperType::Url)
        );
        assert!(has(window, "create-form") && has(window, "create-back") && has(window, "create-submit"));

        set(window, Field::Title, "typed");
        set(window, Field::Source, "https://typed.example.com/");
        let form = form(window);
        window.update(|_, cx| {
            form.update(cx, |form, cx| {
                form.set_pick(Pick::Thumbnail, Path::new("C:\\Pictures\\Cover.png"), cx);
                form.set_pick(Pick::Preview, Path::new("C:\\Pictures\\Preview.txt"), cx);
            });
        });
        draw(window);
        assert!(window.update(|_, cx| form.read(cx).errors().contains(&Field::Preview)));

        click(window, "create-back");
        assert!(
            has(window, "create-tiles") && !has(window, "create-form"),
            "Back shows the tiles"
        );
        assert_eq!(form.read_with(window, |form, _| form.step()), CreateStep::Types);

        click(window, "create-tile-YouTube");
        assert_eq!(
            form.read_with(window, |form, _| form.step()),
            CreateStep::Form(WallpaperType::YouTube)
        );
        let now = values(window);
        assert_eq!(now.title, "", "the title typed for the other type is gone");
        assert_eq!(now.source, "");
        window.update(|_, cx| {
            let form = form.read(cx);
            assert_eq!(form.picked(), (None, None), "the cover is gone");
            assert!(form.errors().is_empty(), "no error is kept");
        });
    }

    #[gpui_kit::test]
    fn create_prefills_author_and_an_example_contact(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        let now = values(window);
        let name = prefill_name();
        assert_eq!(now.author, name, "Author is the OS user name");
        assert!(
            now.contact == prefill_contact(&name, true) || now.contact == prefill_contact(&name, false),
            "Contact is one of the two legacy forms"
        );
        assert_eq!(now.contact, now.contact.to_lowercase(), "lower case");
        assert!(
            now.contact.ends_with("@example.com")
                || (now.contact.starts_with("https://") && now.contact.ends_with(".example.com")),
            "an example.com contact"
        );
    }

    #[gpui_kit::test]
    fn create_refuses_invalid_fields_with_their_errors_and_focuses_the_first(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        for (field, text) in [
            (Field::Source, "not an address"),
            (Field::Title, ""),
            (Field::Description, "A description"),
            (Field::Author, "An Author"),
            (Field::Contact, "not a contact"),
            (Field::Tags, "a,b,c,d,e,f"),
        ] {
            set(window, field, text);
        }
        test_log::start();
        click(window, "create-submit");
        let log = test_log::take();

        assert!(requests_of(&requests).is_empty(), "nothing is sent while a field fails");
        for failing in ["source", "title", "contact", "tags"] {
            let selector: &'static str = Box::leak(format!("create-error-{failing}").into_boxed_str());
            assert!(has(window, selector), "{failing} shows its error line");
        }
        for fine in ["description", "author"] {
            let selector: &'static str = Box::leak(format!("create-error-{fine}").into_boxed_str());
            assert!(!has(window, selector), "{fine} shows none");
        }
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Error.Url").as_deref(),
            Some("Enter a valid web address.")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Error.Tags").as_deref(),
            Some("Enter 1 to 5 tags, separated by commas, each 1 to 20 characters.")
        );
        let form = form(window);
        let source = form
            .read_with(window, |form, cx| form.focus_of(Field::Source, cx))
            .expect("a focus");
        assert!(
            window.update(|window, cx| source.contains_focused(window, cx)),
            "the first failing field holds the focus"
        );

        // Fixing the first moves the focus to the next one.
        set(window, Field::Source, "https://example.com/");
        click(window, "create-submit");
        let title = form
            .read_with(window, |form, cx| form.focus_of(Field::Title, cx))
            .expect("a focus");
        assert!(window.update(|window, cx| title.contains_focused(window, cx)));
        assert!(!has(window, "create-error-source"), "the fixed field shows no error");

        // A field is also checked when it loses the focus.
        set(window, Field::Title, "A title");
        set(window, Field::Contact, "author@example.com");
        set(window, Field::Tags, "one");
        set(window, Field::Source, "bad again");
        let source = form
            .read_with(window, |form, cx| form.focus_of(Field::Source, cx))
            .expect("a focus");
        window.update(|window, cx| {
            window.activate_window();
            window.focus(&source, cx);
        });
        draw(window);
        let author = form
            .read_with(window, |form, cx| form.focus_of(Field::Author, cx))
            .expect("a focus");
        window.update(|window, cx| window.focus(&author, cx));
        draw(window);
        assert!(
            has(window, "create-error-source"),
            "the address is checked when it loses the focus"
        );
    }

    #[gpui_kit::test]
    fn create_sends_the_request_and_shows_the_stages_then_closes_with_a_toast(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);

        test_log::start();
        click(window, "create-submit");
        let log = test_log::take();
        let sent = requests_of(&requests);
        let [PortalRequest::CreateTheme(view)] = sent.as_slice() else {
            panic!("one CreateTheme request: {sent:?}");
        };
        assert_eq!(view.kind, WallpaperType::Url);
        assert_eq!(view.source, "https://example.com/page");
        assert_eq!(view.title, "My Theme");
        assert_eq!(view.description, "A description");
        assert_eq!(view.author, "An Author");
        assert_eq!(view.contact, "author@example.com");
        assert_eq!(view.tags, ["one", "two"]);
        assert_eq!(
            (
                view.thumbnail.as_deref(),
                view.preview.as_deref(),
                view.arguments.as_deref()
            ),
            (None, None, None)
        );
        // The form is read-only, the button reads Creating Theme with a spinner and one line names the stage.
        assert!(form(window).read_with(window, |form, _| form.creating()));
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Creating").as_deref(),
            Some("Creating Theme…")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Progress.Copying").as_deref(),
            Some("Copying files…")
        );
        assert!(has(window, "create-stage"));
        click(window, "create-submit");
        assert!(
            requests_of(&requests).is_empty(),
            "a second click sends nothing while it runs"
        );

        for (step, key, text) in [
            (
                CreateStageView::Preview,
                "Portal.ThemeCreate.Progress.Preview",
                "Making the preview…",
            ),
            (
                CreateStageView::Cover,
                "Portal.ThemeCreate.Progress.Cover",
                "Making the cover…",
            ),
            (
                CreateStageView::Writing,
                "Portal.ThemeCreate.Progress.Writing",
                "Writing the theme details…",
            ),
        ] {
            test_log::start();
            assert!(!stage(window, step), "a stage does not reload the library");
            assert_eq!(drawn(&test_log::take(), key).as_deref(), Some(text));
        }

        // Done closes the dialog, asks for the reload and shows the toast.
        test_log::start();
        let reload = stage(
            window,
            CreateStageView::Done {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            },
        );
        let log = test_log::take();
        assert!(reload, "the library is scanned again");
        assert!(!dialog_open(window), "the dialog closed by itself");
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Created").as_deref(),
            Some("My Theme was added to your library.")
        );

        // Started says the theme is the wallpaper now.
        open_form_of(window, &link, "create-tile-YouTube");
        fill_valid(window);
        set(window, Field::Source, "https://www.youtube.com/watch?v=aaaaaaaaaaa");
        click(window, "create-submit");
        let sent = requests_of(&requests);
        assert!(
            matches!(sent.as_slice(), [PortalRequest::CreateTheme(view)] if view.kind == WallpaperType::YouTube),
            "{sent:?}"
        );
        test_log::start();
        let reload = stage(
            window,
            CreateStageView::Started {
                folder: "AbCdEfGhIjKlMnOpQrStUvWxY".to_owned(),
            },
        );
        let log = test_log::take();
        assert!(reload && !dialog_open(window));
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.CreatedStarted").as_deref(),
            Some("My Theme was added to your library and is now your wallpaper.")
        );
    }

    #[gpui_kit::test]
    fn create_failed_keeps_the_dialog_with_the_reason(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        click(window, "create-submit");
        assert_eq!(requests_of(&requests).len(), 1);

        test_log::start();
        let reload = stage(window, CreateStageView::Failed(CreateFailure::Library));
        let log = test_log::take();
        assert!(!reload);
        assert!(dialog_open(window), "the dialog stays");
        assert!(has(window, "create-failed"));
        let line = drawn(&log, "Portal.ThemeCreate.Failed").expect("the failure line");
        assert!(
            line.starts_with("The theme couldn't be created. Nothing was added to your library.")
                && line.contains("Sucrose couldn't write to your library folder."),
            "{line}"
        );
        assert!(
            !form(window).read_with(window, |form, _| form.creating()),
            "the form is editable again"
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Create").as_deref(),
            Some("Create Theme")
        );
        assert_eq!(values(window).title, "My Theme", "what was typed is kept");

        // A refusal of a field by the service shows that field's error and takes the focus there.
        click(window, "create-submit");
        let _ = requests_of(&requests);
        stage(
            window,
            CreateStageView::Failed(CreateFailure::Invalid(FieldError::Title)),
        );
        assert!(has(window, "create-error-title"));
        let title = form(window)
            .read_with(window, |form, cx| form.focus_of(Field::Title, cx))
            .expect("a focus");
        assert!(window.update(|window, cx| title.contains_focused(window, cx)));
    }

    #[gpui_kit::test]
    fn create_locked_cover_opens_the_file_in_use_dialog(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        click(window, "create-submit");

        test_log::start();
        stage(window, CreateStageView::Failed(CreateFailure::Locked));
        let log = test_log::take();
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Lock.Title").as_deref(),
            Some("File in Use")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Lock.Message").as_deref(),
            Some("The selected file is being used by another process.")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Lock.Close").as_deref(),
            Some("Choose Another File")
        );
        assert!(has(window, "create-notice-message"));

        // Choose Another File closes only the notice: the form is there to pick again.
        click(window, "create-notice-close");
        assert!(!has(window, "create-notice-message"));
        assert!(has(window, "create-submit"), "the Create Theme dialog stays");
        assert!(has(window, "create-failed"));

        // The same for a file that cannot be read.
        click(window, "create-submit");
        test_log::start();
        stage(window, CreateStageView::Failed(CreateFailure::Access));
        let log = test_log::take();
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Access.Title").as_deref(),
            Some("Access Warning")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Access.Message").as_deref(),
            Some("You don't have permission to access the selected file.")
        );
        click(window, "create-notice-close");
        assert!(has(window, "create-submit"));
    }

    #[gpui_kit::test]
    fn create_escape_does_nothing_while_creating(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        click(window, "create-submit");
        assert!(form(window).read_with(window, |form, _| form.creating()));

        window.simulate_keystrokes("escape");
        assert!(dialog_open(window), "Escape does nothing while a create runs");
        click(window, "create-close");
        assert!(dialog_open(window), "Close does nothing either");

        stage(window, CreateStageView::Failed(CreateFailure::Library));
        window.simulate_keystrokes("escape");
        assert!(!dialog_open(window), "Escape closes the dialog when nothing runs");
    }

    #[gpui_kit::test]
    fn create_enter_presses_create_theme_only_when_it_has_the_focus(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        let title = form(window)
            .read_with(window, |form, cx| form.focus_of(Field::Title, cx))
            .expect("a focus");
        window.update(|window, cx| window.focus(&title, cx));
        draw(window);
        window.simulate_keystrokes("enter");
        draw(window);
        assert!(requests_of(&requests).is_empty(), "Enter in a field creates nothing");
        assert!(dialog_open(window), "and closes nothing");

        let create = form(window).read_with(window, |form, _| form.create_focus.clone());
        window.update(|window, cx| window.focus(&create, cx));
        draw(window);
        window.simulate_keystrokes("enter");
        draw(window);
        assert_eq!(
            requests_of(&requests).len(),
            1,
            "Enter on the focused button creates once"
        );
    }

    #[gpui_kit::test]
    fn create_pickers_refuse_a_wrong_extension_and_take_a_right_one(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        let note_before = {
            test_log::start();
            draw(window);
            test_log::take()
        };
        assert!(
            drawn(&note_before, "Portal.ThemeCreate.CoverNote").is_some()
                && drawn(&note_before, "Portal.ThemeCreate.PreviewNote.Default").is_some(),
            "nothing chosen: the notes"
        );

        let answer = |window: &mut VisualTestContext, path: &str| {
            let path = PathBuf::from(path);
            window.simulate_path_prompt_response(move |options| {
                assert!(options.files && !options.multiple && !options.directories);
                Some(vec![path.clone()])
            });
            draw(window);
        };
        let form = form(window);
        let state = |window: &mut VisualTestContext| {
            window.update(|_, cx| {
                let form = form.read(cx);
                (
                    form.picked().0.map(str::to_owned),
                    form.picked().1.map(str::to_owned),
                    form.errors().clone(),
                )
            })
        };

        click(window, "create-pick-thumbnail");
        assert!(window.did_prompt_for_paths());
        answer(window, "C:\\Pictures\\Cover.txt");
        let (cover, _, errors) = state(window);
        assert_eq!(cover, None, "a text file is not a cover");
        assert!(errors.contains(&Field::Thumbnail) && has(window, "create-error-thumbnail"));

        click(window, "create-pick-thumbnail");
        answer(window, "C:\\Pictures\\Cover.PNG");
        let (cover, _, errors) = state(window);
        assert_eq!(cover.as_deref(), Some("C:\\Pictures\\Cover.PNG"), "any letter case");
        assert!(!errors.contains(&Field::Thumbnail));
        assert!(
            has(window, "create-remove-thumbnail"),
            "Remove File shows once a file is chosen"
        );

        click(window, "create-pick-preview");
        answer(window, "C:\\Pictures\\Preview.png");
        assert!(state(window).2.contains(&Field::Preview), "only a GIF is a preview");
        click(window, "create-pick-preview");
        answer(window, "C:\\Pictures\\Preview.gif");
        assert_eq!(state(window).1.as_deref(), Some("C:\\Pictures\\Preview.gif"));

        click(window, "create-submit");
        let sent = requests_of(&requests);
        let [PortalRequest::CreateTheme(view)] = sent.as_slice() else {
            panic!("one request: {sent:?}");
        };
        assert_eq!(view.thumbnail.as_deref(), Some("C:\\Pictures\\Cover.PNG"));
        assert_eq!(view.preview.as_deref(), Some("C:\\Pictures\\Preview.gif"));
        stage(window, CreateStageView::Failed(CreateFailure::Library));

        click(window, "create-remove-thumbnail");
        assert_eq!(state(window).0, None, "Remove File takes the cover back");
        assert!(!has(window, "create-remove-thumbnail"));
    }

    #[gpui_kit::test]
    fn create_prefill_opens_step_two_with_the_type_and_the_source(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        let first = link.clone();
        window.update(|window, cx| {
            prefill(
                WallpaperType::YouTube,
                "https://www.youtube.com/watch?v=aaaaaaaaaaa".to_owned(),
                first,
                window,
                cx,
            );
        });
        draw(window);
        assert!(has(window, "create-form"), "the tiles are skipped");
        assert_eq!(
            form(window).read_with(window, |form, _| form.step()),
            CreateStep::Form(WallpaperType::YouTube)
        );
        assert_eq!(values(window).source, "https://www.youtube.com/watch?v=aaaaaaaaaaa");

        // The open dialog changes to the form of the dropped address.
        let second = link.clone();
        window.update(|window, cx| {
            prefill(
                WallpaperType::Url,
                "https://example.com/".to_owned(),
                second,
                window,
                cx,
            )
        });
        draw(window);
        assert_eq!(
            form(window).read_with(window, |form, _| form.step()),
            CreateStep::Form(WallpaperType::Url)
        );
        assert_eq!(values(window).source, "https://example.com/");
    }

    #[gpui_kit::test]
    fn create_losing_the_service_ends_the_wait(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        click(window, "create-submit");
        assert!(form(window).read_with(window, |form, _| form.creating()));
        let log = {
            test_log::start();
            window.update(|_, cx| super::set_connected(false, cx));
            draw(window);
            test_log::take()
        };
        assert!(!form(window).read_with(window, |form, _| form.creating()));
        assert!(has(window, "create-failed"), "the form says why and is editable");
        // WR-22: the line names the lost connection, not the library folder.
        assert!(
            drawn(&log, "Portal.Connection.Lost").is_some(),
            "the lost-connection line"
        );
        assert!(
            drawn(&log, "Portal.ThemeImport.LocationError").is_none(),
            "not the library folder text"
        );
        assert!(drawn(&log, "Portal.ThemeCreate.Failed").is_none());

        // The link is back: the line goes and Create Theme works again.
        window.update(|_, cx| super::set_connected(true, cx));
        draw(window);
        assert!(!has(window, "create-failed"));
        assert!(!form(window).read_with(window, |form, _| form.lost));
    }

    /// WR-17: with the link down Create Theme sends nothing and never enters the waiting state (Close and Escape stay free);
    /// when the link is back it sends.
    #[gpui_kit::test]
    fn create_with_the_link_down_sends_nothing_and_never_waits(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        window.update(|_, cx| super::set_connected(false, cx));
        draw(window);
        let dialog = form(window);
        window.update(|window, cx| dialog.update(cx, |form, cx| form.submit(window, cx)));
        draw(window);
        assert!(
            !form(window).read_with(window, |form, _| form.creating()),
            "no waiting state"
        );
        assert!(requests_of(&requests).is_empty(), "nothing was sent");
        window.simulate_keystrokes("escape");
        assert!(!dialog_open(window), "Escape closes the dialog");

        // The link is back: a dialog opened now sends.
        window.update(|_, cx| crate::dialogs::set_link_up(true, cx));
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        click(window, "create-submit");
        assert!(form(window).read_with(window, |form, _| form.creating()));
        assert!(
            requests_of(&requests)
                .iter()
                .any(|request| matches!(request, PortalRequest::CreateTheme(_)))
        );
    }

    /// WR-17: a dialog opened while the link is down starts with Create Theme refused, and the link coming up releases it.
    #[gpui_kit::test]
    fn create_opened_with_the_link_down_waits_for_the_link(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        window.update(|_, cx| crate::dialogs::set_link_up(false, cx));
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        click(window, "create-submit");
        assert!(!form(window).read_with(window, |form, _| form.creating()));
        assert!(requests_of(&requests).is_empty());
        window.update(|_, cx| super::set_connected(true, cx));
        draw(window);
        click(window, "create-submit");
        assert!(form(window).read_with(window, |form, _| form.creating()));
    }

    #[gpui_kit::test]
    fn create_gif_tile_comes_first_and_its_drop_zone_opens_the_picker(cx: &mut TestAppContext) {
        use gpui_kit::{ExternalPaths, FileDropEvent};

        let (window, link, requests) = window("EN", cx);
        test_log::start();
        open(window, &link);
        let gif = bounds(window, "create-tile-Gif");
        let url = bounds(window, "create-tile-Url");
        assert!(gif.right() <= url.left(), "the Gif tile comes first: {gif:?} {url:?}");

        click(window, "create-tile-Gif");
        let log = test_log::take();
        assert_eq!(
            form(window).read_with(window, |form, _| form.step()),
            CreateStep::Form(WallpaperType::Gif)
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.DragDrop.Gif").as_deref(),
            Some("Drag and drop your gif file here")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.PreviewNote.Gif").as_deref(),
            Some("Sucrose will make a smaller copy of the GIF.")
        );
        let zone = bounds(window, "create-drop");
        assert!((f32::from(zone.size.width) - 592.).abs() < 0.5, "{zone:?} is 592 wide");
        assert!((f32::from(zone.size.height) - 96.).abs() < 0.5, "{zone:?} is 96 high");
        assert!(!has(window, "create-source"), "a Gif theme has no address field");
        assert!(!has(window, "create-remove-source"));
        draw(window);
        draw(window);
        let handle = form(window).read_with(window, |form, _| form.drop_focus.clone());
        assert!(
            window.update(|window, cx| handle.contains_focused(window, cx)),
            "the drop zone holds the focus when the form opens"
        );

        // The zone is a button: a click asks for the native picker (nothing is chosen here).
        click(window, "create-drop-pick");
        assert!(values(window).source.is_empty());

        // A file of another type is refused with the field's error; a Gif is kept with its name and size.
        let folder = std::env::temp_dir().join(format!("sucrose-portal-create-gif-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        let (picture, text) = (folder.join("Moving Picture.gif"), folder.join("notes.txt"));
        std::fs::write(&picture, vec![7_u8; 2048]).expect("a gif-named file");
        std::fs::write(&text, b"text").expect("a text file");
        let drop_paths = |window: &mut VisualTestContext, paths: &[&Path]| {
            let at = bounds(window, "create-drop").center();
            let list = ExternalPaths(paths.iter().map(|path| path.to_path_buf()).collect());
            window.simulate_event(FileDropEvent::Entered {
                position: at,
                paths: list,
            });
            window.simulate_event(FileDropEvent::Submit { position: at });
            window.simulate_event(FileDropEvent::Exited);
            draw(window);
        };
        drop_paths(window, &[&text]);
        assert!(has(window, "create-error-source"), "a text file is refused");
        assert!(values(window).source.is_empty());
        drop_paths(window, &[&picture, &text]);
        assert!(values(window).source.is_empty(), "two files are not one source");
        drop_paths(window, &[&picture]);
        assert_eq!(values(window).source, picture.to_string_lossy());
        assert!(!has(window, "create-error-source"));
        assert!(has(window, "create-remove-source") && has(window, "create-drop-name"));
        assert!(
            has(window, "create-drop-size"),
            "the size is read once the background task ran"
        );

        // The Create button sends the picked file as the source.
        set(window, Field::Title, "My Gif");
        set(window, Field::Description, "A description");
        set(window, Field::Tags, "one");
        click(window, "create-submit");
        let sent = requests_of(&requests);
        let [PortalRequest::CreateTheme(view)] = sent.as_slice() else {
            panic!("one CreateTheme: {sent:?}");
        };
        assert_eq!(view.kind, WallpaperType::Gif);
        assert_eq!(view.source, picture.to_string_lossy());

        // Remove File empties the zone again.
        stage(window, CreateStageView::Failed(CreateFailure::Library));
        click(window, "create-remove-source");
        assert!(values(window).source.is_empty());
        assert!(!has(window, "create-remove-source") && has(window, "create-drop-text"));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[gpui_kit::test]
    fn create_video_tile_follows_gif_and_url_and_reads_its_note(cx: &mut TestAppContext) {
        use gpui_kit::{ExternalPaths, FileDropEvent};

        let (window, link, requests) = window("EN", cx);
        test_log::start();
        open(window, &link);
        let (web, video, youtube) = (
            bounds(window, "create-tile-Web"),
            bounds(window, "create-tile-Video"),
            bounds(window, "create-tile-YouTube"),
        );
        assert!(
            web.bottom() <= video.top() && video.right() <= youtube.left(),
            "the Video tile starts the second row, YouTube follows it: {web:?} {video:?} {youtube:?}"
        );

        click(window, "create-tile-Video");
        let log = test_log::take();
        assert_eq!(
            form(window).read_with(window, |form, _| form.step()),
            CreateStep::Form(WallpaperType::Video)
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.DragDrop.Video").as_deref(),
            Some("Drag and drop your video file here")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.PreviewNote.Video").as_deref(),
            Some("Sucrose will make a short preview from the video.")
        );
        assert!(has(window, "create-drop"), "a Video theme has the drop zone");
        assert!(!has(window, "create-source"), "a Video theme has no address field");

        // A Gif is refused as a video source, a video file with any letter case is kept, and Create sends it.
        let folder = std::env::temp_dir().join(format!("sucrose-portal-create-video-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        let (clip, picture) = (folder.join("Holiday Clip.MP4"), folder.join("picture.gif"));
        std::fs::write(&clip, vec![7_u8; 4096]).expect("a video-named file");
        std::fs::write(&picture, b"gif").expect("a gif-named file");
        let drop_paths = |window: &mut VisualTestContext, path: &Path| {
            let at = bounds(window, "create-drop").center();
            window.simulate_event(FileDropEvent::Entered {
                position: at,
                paths: ExternalPaths([path.to_path_buf()].into_iter().collect()),
            });
            window.simulate_event(FileDropEvent::Submit { position: at });
            window.simulate_event(FileDropEvent::Exited);
            draw(window);
        };
        drop_paths(window, &picture);
        assert!(has(window, "create-error-source"), "a Gif is no video");
        assert!(values(window).source.is_empty());
        drop_paths(window, &clip);
        assert_eq!(values(window).source, clip.to_string_lossy());
        set(window, Field::Title, "My Video");
        set(window, Field::Description, "A description");
        set(window, Field::Tags, "one");
        click(window, "create-submit");
        let sent = requests_of(&requests);
        let [PortalRequest::CreateTheme(view)] = sent.as_slice() else {
            panic!("one CreateTheme: {sent:?}");
        };
        assert_eq!(view.kind, WallpaperType::Video);
        assert_eq!(view.source, clip.to_string_lossy());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[gpui_kit::test]
    fn create_stop_creating_sends_cancel_and_returns_to_the_form(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Url");
        fill_valid(window);
        assert!(!has(window, "create-stop"), "no Stop Creating before a create runs");
        click(window, "create-submit");
        let _ = requests_of(&requests);
        assert!(form(window).read_with(window, |form, _| form.creating()));
        assert!(
            has(window, "create-stop"),
            "Stop Creating shows beside Creating Theme while a create runs"
        );

        // Stop Creating asks the service at once, with no confirmation, and waits for its answer.
        click(window, "create-stop");
        assert_eq!(requests_of(&requests), [PortalRequest::CancelCreate]);
        assert!(form(window).read_with(window, |form, _| form.creating() && form.stopping()));
        click(window, "create-stop");
        assert!(requests_of(&requests).is_empty(), "a second press sends nothing");
        assert!(!has(window, "create-notice-message"), "no confirmation dialog");

        // The service answers Cancelled: the form is editable again with what was typed, the dialog stays and nothing failed.
        let reload = stage(window, CreateStageView::Cancelled);
        assert!(!reload, "nothing reaches the library");
        assert!(dialog_open(window));
        assert!(!form(window).read_with(window, |form, _| form.creating() || form.stopping()));
        assert!(!has(window, "create-stop") && !has(window, "create-failed"));
        assert_eq!(values(window).title, "My Theme");
        click(window, "create-submit");
        assert!(
            matches!(requests_of(&requests).as_slice(), [PortalRequest::CreateTheme(_)]),
            "it can be created again"
        );
    }

    /// A scratch folder of its own, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sucrose-portal-create-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("a scratch folder");
            Self(dir)
        }

        /// A page in a folder of its own with one more file next to it; returns the page.
        fn site(&self, name: &str, page: &str) -> PathBuf {
            let folder = self.0.join(name);
            std::fs::create_dir_all(&folder).expect("a site folder");
            std::fs::write(folder.join(page), b"<html></html>").expect("a page");
            std::fs::write(folder.join("app.js"), b"1234567").expect("a script");
            folder.join(page)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The guard's state of the open form.
    fn guard_of(window: &mut VisualTestContext) -> Option<GuardView> {
        form(window).read_with(window, |form, _| form.guard())
    }

    /// Chooses the file at `path` as the source, as the picker or a drop would.
    fn choose(window: &mut VisualTestContext, path: &Path) {
        let form = form(window);
        window.update(|window, cx| form.update(cx, |form, cx| form.choose_source(path, window, cx)));
    }

    /// Delivers the answer of the scan `run` as the background task would.
    fn answer_without_drawing(window: &mut VisualTestContext, run: u64, outcome: GuardOutcome) {
        let form = form(window);
        window.update(|_, cx| form.update(cx, |form, cx| form.on_guard(run, Ok(outcome), cx)));
    }

    /// Delivers the answer of the scan `run` and draws the dialog again.
    fn answer(window: &mut VisualTestContext, run: u64, outcome: GuardOutcome) {
        answer_without_drawing(window, run, outcome);
        draw(window);
    }

    fn run_of(window: &mut VisualTestContext) -> u64 {
        form(window).read_with(window, |form, _| form.guard_run)
    }

    #[gpui_kit::test]
    fn create_web_guard_panel_shows_scanning_then_ready(cx: &mut TestAppContext) {
        let scratch = Scratch::new("web-guard");
        let page = scratch.site("My Site", "index.html");
        let folder = page.parent().expect("a folder").to_string_lossy().into_owned();
        let (window, link, requests) = window("EN", cx);
        test_log::start();
        open_form_of(window, &link, "create-tile-Web");
        let log = test_log::take();
        assert_eq!(
            form(window).read_with(window, |form, _| form.step()),
            CreateStep::Form(WallpaperType::Web)
        );
        // The form of a Web theme: a picker button, no drop zone and no address field, and no panel before a file is chosen.
        assert!(has(window, "create-source-pick"), "an HTML picker button");
        assert!(!has(window, "create-drop") && !has(window, "create-source"));
        assert!(!has(window, "create-guard") && guard_of(window).is_none());
        assert_eq!(drawn(&log, "Portal.ThemeCreate.Web").as_deref(), Some("Web Theme"));
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.WebSource.Title").as_deref(),
            Some("Select Web Page")
        );
        // The pickers beside it keep the generated-preview note of the types without one.
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.PreviewNote.Default").as_deref(),
            Some("Sucrose will use its default preview.")
        );

        // A page with another extension is refused like any other source; a page is kept and its folder is counted.
        choose(window, &scratch.0.join("notes.txt"));
        draw(window);
        assert!(has(window, "create-error-source") && guard_of(window).is_none());
        test_log::start();
        choose(window, &page);
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        let log = test_log::take();
        assert_eq!(
            guard_of(window),
            Some(GuardView::Scanning),
            "the scan is on the background thread"
        );
        assert!(has(window, "create-guard"), "the panel shows at once");
        assert!(
            drawn(&log, "Portal.ThemeCreate.Guard.Scanning")
                .is_some_and(|text| text.starts_with("Counting the files in ") && text.contains(&folder)),
            "{log:?}"
        );

        test_log::start();
        draw(window);
        let log = test_log::take();
        let Some(GuardView::Answer(GuardOutcome::Ready { files, bytes })) = guard_of(window) else {
            panic!("a small folder is ready: {:?}", guard_of(window));
        };
        assert_eq!((files, bytes), (2, 20));
        let text = drawn(&log, "Portal.ThemeCreate.Guard.Ready").expect("the ready text is drawn");
        assert!(
            text.starts_with("Sucrose copies the whole folder ") && text.contains(&folder),
            "{text}"
        );
        assert!(
            text.contains("Files: 2.") && text.contains("Size: 20 B."),
            "the count and the size are shown, no plural sentence: {text}"
        );
        assert!(has(window, "create-source-path") && has(window, "create-remove-source"));

        // Large keeps Create Theme enabled and shows the warning text.
        test_log::start();
        let run = run_of(window);
        answer(
            window,
            run,
            GuardOutcome::Large {
                files: 2_001,
                bytes: 600 * 1024 * 1024,
            },
        );
        let log = test_log::take();
        let text = drawn(&log, "Portal.ThemeCreate.Guard.Large").expect("the large text is drawn");
        assert!(
            text.starts_with("This folder is large.")
                && text.contains("Files: 2001.")
                && text.contains("Size: 600.0 MB."),
            "{text}"
        );
        for (field, value) in [
            (Field::Title, "My Web"),
            (Field::Description, "A description"),
            (Field::Tags, "one"),
        ] {
            set(window, field, value);
        }
        click(window, "create-submit");
        let sent = requests_of(&requests);
        let [PortalRequest::CreateTheme(view)] = sent.as_slice() else {
            panic!("a large folder can still be created: {sent:?}");
        };
        assert_eq!(view.kind, WallpaperType::Web);
        assert_eq!(view.source, page.to_string_lossy());
        assert_eq!(view.arguments, None);
    }

    #[gpui_kit::test]
    fn create_guard_refused_disables_create_and_a_new_pick_rescans(cx: &mut TestAppContext) {
        let scratch = Scratch::new("web-refused");
        let (first, second) = (scratch.site("First", "a.html"), scratch.site("Second", "b.htm"));
        let (window, link, requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Web");
        for (field, value) in [
            (Field::Title, "My Web"),
            (Field::Description, "A description"),
            (Field::Tags, "one"),
        ] {
            set(window, field, value);
        }
        choose(window, &first);
        draw(window);

        // A refusal shows the destructive panel with the reason and keeps Create Theme from sending anything.
        test_log::start();
        let run = run_of(window);
        answer(window, run, GuardOutcome::Refused(GuardRefusal::Desktop));
        let log = test_log::take();
        let text = drawn(&log, "Portal.ThemeCreate.Guard.Refused").expect("the refused text is drawn");
        assert!(
            text.starts_with("Sucrose won't copy ") && text.contains("because it is your Desktop. Choose the file"),
            "{text}"
        );
        assert!(form(window).read_with(window, |form, _| form.guard_blocks()));
        click(window, "create-submit");
        assert!(
            requests_of(&requests).is_empty(),
            "a refused folder cannot be copied by any button"
        );
        let open_form = form(window);
        window.update(|window, cx| open_form.update(cx, |form, cx| form.submit(window, cx)));
        assert!(requests_of(&requests).is_empty(), "nor by Enter");

        // The size and count reasons name the limit and what was counted.
        test_log::start();
        answer(
            window,
            run,
            GuardOutcome::Refused(GuardRefusal::TooMany { files: 20_001 }),
        );
        answer(
            window,
            run,
            GuardOutcome::Refused(GuardRefusal::TooLarge { bytes: 2_147_483_649 }),
        );
        let log = test_log::take();
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Guard.Reason.TooMany").as_deref(),
            Some("it holds more than 20000 files (20001)")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeCreate.Guard.Reason.TooLarge").as_deref(),
            Some("it is larger than 2.0 GB (2.0 GB)")
        );

        // Another pick starts a new scan; its answer lifts the block and Create Theme sends the new file.
        choose(window, &second);
        assert_eq!(guard_of(window), Some(GuardView::Scanning));
        assert!(!form(window).read_with(window, |form, _| form.guard_blocks()));
        draw(window);
        assert!(matches!(
            guard_of(window),
            Some(GuardView::Answer(GuardOutcome::Ready { files: 2, .. }))
        ));
        click(window, "create-submit");
        let sent = requests_of(&requests);
        let [PortalRequest::CreateTheme(view)] = sent.as_slice() else {
            panic!("the new pick is created: {sent:?}");
        };
        assert_eq!(view.source, second.to_string_lossy());

        // The service's own check refuses a folder the panel let through: its reason is shown and the panel agrees.
        test_log::start();
        stage(
            window,
            CreateStageView::Failed(CreateFailure::Guard(GuardRefusal::Profile)),
        );
        let log = test_log::take();
        assert!(has(window, "create-failed") && has(window, "create-guard"));
        assert!(form(window).read_with(window, |form, _| form.guard_blocks()));
        assert!(
            drawn(&log, "Portal.ThemeCreate.Guard.Reason.Profile").is_some(),
            "{log:?}"
        );
    }

    #[gpui_kit::test]
    fn create_guard_drops_an_older_scan_answer(cx: &mut TestAppContext) {
        let scratch = Scratch::new("web-older");
        let (first, second) = (scratch.site("First", "a.html"), scratch.site("Second", "b.html"));
        let (window, link, _requests) = window("EN", cx);
        open_form_of(window, &link, "create-tile-Web");
        choose(window, &first);
        let older = run_of(window);
        choose(window, &second);
        let newer = run_of(window);
        assert_eq!(newer, older + 1, "each pick is a new scan");

        // The answer of the first scan arrives after the second pick: it changes nothing.
        answer_without_drawing(window, older, GuardOutcome::Refused(GuardRefusal::Drive));
        assert_eq!(guard_of(window), Some(GuardView::Scanning));
        draw(window);
        assert!(matches!(
            guard_of(window),
            Some(GuardView::Answer(GuardOutcome::Ready { .. }))
        ));
        answer(window, older, GuardOutcome::Refused(GuardRefusal::Drive));
        assert!(
            matches!(guard_of(window), Some(GuardView::Answer(GuardOutcome::Ready { .. }))),
            "the newer answer stays"
        );
        assert!(!form(window).read_with(window, |form, _| form.guard_blocks()));

        // Remove File forgets the guard, and an answer that arrives after it is dropped too.
        click(window, "create-remove-source");
        assert!(guard_of(window).is_none() && !has(window, "create-guard"));
        answer(window, newer, GuardOutcome::Refused(GuardRefusal::Drive));
        assert!(guard_of(window).is_none());
    }

    /// Opens the dialog in the language of `code` on the form and returns the bounds of the parts the RTL test compares.
    fn parts(code: &str, cx: &mut TestAppContext) -> [Bounds<Pixels>; 8] {
        let (window, link, _requests) = window(code, cx);
        open(window, &link);
        let url = bounds(window, "create-tile-Url");
        // The tiles wrap after three: Url and Web share the first row.
        let video = bounds(window, "create-tile-Web");
        click(window, "create-tile-Url");
        let parts = [
            url,
            video,
            bounds(window, "create-back"),
            bounds(window, "create-heading"),
            bounds(window, "create-label-title"),
            bounds(window, "create-counter-title"),
            bounds(window, "create-close"),
            bounds(window, "create-submit"),
        ];
        // The next window of the test opens its own dialog.
        click(window, "create-close");
        parts
    }

    #[gpui_kit::test]
    fn rtl_create_mirrors_tiles_back_counters_and_footer(cx: &mut TestAppContext) {
        let [url, video, back, heading, label, counter, close, submit] = parts("EN", cx);
        assert!(url.right() <= video.left(), "English: Url, then Web");
        assert!(back.right() <= heading.left(), "English: Back before the heading");
        assert!(
            label.right() <= counter.left(),
            "English: the counter at the right end of the label line"
        );
        assert!(close.right() <= submit.left(), "English: Close, then Create Theme");

        for code in ["AR", "HE"] {
            let [url, video, back, heading, label, counter, close, submit] = parts(code, cx);
            assert!(video.right() <= url.left(), "{code}: the tiles flow right to left");
            assert!(
                heading.right() <= back.left(),
                "{code}: Back at the start (right) edge of the title row"
            );
            assert!(
                counter.right() <= label.left(),
                "{code}: the counter at the left end of the label line"
            );
            assert!(
                close.right() <= submit.left(),
                "{code}: the primary action stays at the right edge, after Close"
            );
        }
    }

    #[gpui_kit::test]
    fn create_every_text_resolves(cx: &mut TestAppContext) {
        cx.update(|cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        // Every key the dialog names, read from its source, has an English text.
        let production = include_str!("create.rs")
            .split("\n#[cfg(test)]\nmod tests")
            .next()
            .expect("the production part");
        let mut keys: Vec<String> = Vec::new();
        for part in production.split("\"Portal.ThemeCreate.").skip(1) {
            if let Some(name) = part.split('"').next() {
                keys.push(format!("Portal.ThemeCreate.{name}"));
            }
        }
        for (kind, _) in TILES {
            let name = super::type_key(kind);
            keys.push(format!("Portal.ThemeCreate.{name}"));
            keys.push(format!("Portal.ThemeCreate.{name}.Description"));
        }
        keys.push("Portal.MainWindow.MenuCreateWallpaperTip".to_owned());
        keys.push("Portal.ThemeImport.LocationError".to_owned());
        for needed in [
            "Portal.ThemeCreate.Title",
            "Portal.ThemeCreate.Create",
            "Portal.ThemeCreate.Creating",
            "Portal.ThemeCreate.Failed",
            "Portal.ThemeCreate.Error.Tags",
            "Portal.ThemeCreate.Url",
            "Portal.ThemeCreate.YouTube.Description",
            "Portal.ThemeCreate.Progress.Writing",
        ] {
            assert!(keys.iter().any(|key| key == needed), "{needed} is used by the code");
        }
        for key in &keys {
            // A key the code builds (a placeholder or a stem that ends with a dot) is checked through its parts.
            if key.contains('{') || key.ends_with('.') {
                continue;
            }
            let text = i18n::tr(key);
            assert!(
                !text.is_empty() && text.as_ref() != key.as_str(),
                "{key} has an English text"
            );
        }
        // The text with placeholders fills them for every reason a failure can have.
        for failure in [
            CreateFailure::Library,
            CreateFailure::Locked,
            CreateFailure::Access,
            CreateFailure::Invalid(FieldError::Arguments),
            CreateFailure::Invalid(FieldError::Source),
            CreateFailure::Guard(GuardRefusal::Drive),
            CreateFailure::Guard(GuardRefusal::Profile),
            CreateFailure::Guard(GuardRefusal::Desktop),
            CreateFailure::Guard(GuardRefusal::Documents),
            CreateFailure::Guard(GuardRefusal::Downloads),
            CreateFailure::Guard(GuardRefusal::ProgramFiles),
            CreateFailure::Guard(GuardRefusal::Windows),
            CreateFailure::Guard(GuardRefusal::TooLarge { bytes: 2_147_483_649 }),
            CreateFailure::Guard(GuardRefusal::TooMany { files: 20_001 }),
        ] {
            let line = i18n::tr_with(
                "Portal.ThemeCreate.Failed",
                &[("reason", super::reason(failure, "A Folder").as_ref())],
            );
            assert!(
                !line.contains("%{") && !line.contains("Portal.ThemeCreate"),
                "{failure:?}: {line}"
            );
        }
        for key in ["Portal.ThemeCreate.Created", "Portal.ThemeCreate.CreatedStarted"] {
            let line = i18n::tr_with(key, &[("title", "A Title")]);
            assert!(line.starts_with("A Title ") && !line.contains("%{"), "{line}");
        }
    }
}
