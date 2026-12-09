//! The Edit Theme dialog (THEM-02, UI-SPEC "Theme dialogs (Round C)" Edit Theme, E8): opened from the Edit Theme item of a library card's
//! menu. It follows the legacy dialog (`ThemeEdit.xaml`): a Localization select whose first item is Default and then the 25 languages by their
//! own names, each item with a status (complete, changed, only one of title and description, empty), the Title and Description of the
//! chosen language, Author, Contact, Tags and, for an Application theme, Arguments. What was typed for one language is kept while
//! another is chosen; the fields and their limits are the ones of the Create Theme dialog (`create.rs`: [`field_block`],
//! [`field_invalid`] and the rules of [`sucrose_core::author`]).
//!
//! The Portal writes no file: Save Theme sends [`PortalRequest::SaveTheme`] and the dialog waits for the [`SaveOutcome`] of the service, which
//! checks the fields again, raises the version with the legacy step and writes `SucroseInfo.json`. A theme that plays is saved too and not
//! restarted. Closing with unsaved changes asks "Discard your changes?".

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IndexPath, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::DialogId,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    select::{Select, SelectEvent, SelectItem, SelectState},
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::{
    author::{
        self, ARGUMENTS_MAX, AUTHOR_MAX, CONTACT_MAX, DESCRIPTION_MAX, FieldError, TAGS_TEXT_MAX, TITLE_MAX,
        known_language_code,
    },
    language::{self, Language},
    library::LibraryTheme,
    theme::{LocalizedText, WallpaperType},
    version::LegacyVersion,
};
use sucrose_ipc::portal::{PortalRequest, SaveOutcome, ThemeEditView};

use super::{
    DIALOG_WIDTH, body,
    create::{
        COLUMN_WIDTH, DESCRIPTION_HEIGHT, Field, Values, error_key, error_line, field_block, field_invalid, type_key,
    },
    footer,
};
use crate::{
    i18n::{tr, tr_with},
    ipc::ServiceLink,
    settings::row::SELECT_WIDTH,
    theme::{self, Mirror as _, text_tip},
};

/// Width of the dialog (UI-SPEC Layout "Theme dialogs (Round C)", Edit Theme).
pub const EDIT_WIDTH: f32 = 640.0;
/// How many options of the language list show before it scrolls.
const VISIBLE_LANGUAGES: usize = 8;
/// The height of one option of the list and the padding around it.
const OPTION_HEIGHT: f32 = 32.0;
const LIST_PADDING: f32 = 8.0;
/// The size of the status icon of a language.
const STATUS_ICON: f32 = 12.0;
/// The code of the Default language in the buffers and in the select.
const DEFAULT: &str = "";

/// What the dialog starts from: one theme of the library as the scan read it.
#[derive(Debug, Clone)]
pub struct EditData {
    /// The theme's folder name in the library.
    pub folder: String,
    /// The title the card shows, which the discard question names.
    pub title: String,
    /// The type of the theme (read-only in the dialog).
    pub kind: WallpaperType,
    /// What the theme's description holds now, in the form the request carries it.
    pub view: ThemeEditView,
    /// The version the save raises.
    pub version: LegacyVersion,
    /// The locale the Portal speaks: its language is the one the select opens on when the theme has texts for it.
    pub ui_language: String,
}

impl EditData {
    /// The data of `theme`. Language codes are the upper case codes of the 25 languages (a theme may spell them in another letter case
    /// and the library reads them ignoring it); an entry for a code that is none of the 25 is not shown and is not saved again.
    pub fn from_theme(theme: &LibraryTheme, ui_language: &str) -> Self {
        let info = &theme.info;
        let mut localization = BTreeMap::new();
        for (code, text) in info.localization.iter().flatten() {
            // A known code in another letter case is shown under the upper case one (the exact spelling wins when both exist);
            // an entry under any other key is not the dialog's and the service leaves it as it is.
            if let Some(known) = known_language_code(code) {
                if code == known {
                    localization.insert(known.to_owned(), text.clone());
                } else {
                    localization.entry(known.to_owned()).or_insert_with(|| text.clone());
                }
            }
        }
        Self {
            folder: theme.folder.clone(),
            title: sucrose_core::library::display_title(info, &theme.folder, ui_language).to_owned(),
            kind: info.kind,
            view: ThemeEditView {
                title: info.title.clone(),
                description: info.description.clone(),
                author: info.author.clone(),
                contact: info.contact.clone(),
                tags: info.tags.clone().filter(|tags| !tags.is_empty()),
                arguments: info.arguments.clone().filter(|text| !text.is_empty()),
                localization: (!localization.is_empty()).then_some(localization),
            },
            version: info.version,
            ui_language: ui_language.to_owned(),
        }
    }
}

/// What a language of the select shows about its texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Both texts are there and as the theme has them.
    Complete,
    /// Both texts are there and differ from what the theme has.
    Changed,
    /// Only one of the title and the description is there: Save Theme waits.
    Partial,
    /// Neither text is there.
    Empty,
}

impl Status {
    /// The icon of the status (UI-SPEC: `CircleCheck`, `Pencil`, `Ban` and a muted `CircleX`).
    fn icon(self) -> IconName {
        match self {
            Self::Complete => IconName::CircleCheck,
            Self::Changed => IconName::Pencil,
            Self::Partial => IconName::Ban,
            Self::Empty => IconName::CircleX,
        }
    }
}

/// One option of the Localization select.
#[derive(Clone)]
struct LangChoice {
    /// The upper case code, or [`DEFAULT`].
    code: String,
    /// The name of the language in its own language, or the word Default.
    name: SharedString,
    status: Status,
}

impl LangChoice {
    /// The status icon and the name, in the reading order of the UI language. The name is drawn in its own direction.
    fn element(&self) -> AnyElement {
        theme::row()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_none()
                    .when(self.status == Status::Empty, |icon| icon.opacity(0.5))
                    .child(Icon::new(self.status.icon()).with_size(px(STATUS_ICON))),
            )
            .child(div().min_w_0().truncate().child(theme::own_direction(&self.name)))
            .into_any_element()
    }
}

impl SelectItem for LangChoice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.name.clone()
    }

    /// The box shows the chosen option; it cuts a long name, so the whole name is its tooltip.
    fn display_title(&self) -> Option<AnyElement> {
        let full = self.name.clone();
        Some(
            div()
                .id("edit-select-value")
                .debug_selector(|| "edit-select-value".to_owned())
                .child(self.element())
                .tooltip(move |window, cx| text_tip(full.clone()).build(window, cx))
                .into_any_element(),
        )
    }

    fn value(&self) -> &String {
        &self.code
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.element()
    }
}

/// The key of the label of a field.
fn label_key(field: Field) -> &'static str {
    match field {
        Field::Title => "Portal.ThemeEdit.ThemeTitle",
        Field::Description => "Portal.ThemeEdit.ThemeDescription",
        Field::Author => "Portal.ThemeEdit.ThemeAuthor",
        Field::Contact => "Portal.ThemeEdit.ThemeContact",
        Field::Tags => "Portal.ThemeEdit.ThemeTags",
        Field::Arguments => "Portal.ThemeEdit.ThemeArguments",
        Field::Source | Field::Thumbnail | Field::Preview => "Portal.ThemeEdit.ThemeTitle",
    }
}

/// The refusal the error line of a field shows.
fn refusal_of(field: Field) -> Option<FieldError> {
    match field {
        Field::Title => Some(FieldError::Title),
        Field::Description => Some(FieldError::Description),
        Field::Author => Some(FieldError::Author),
        Field::Contact => Some(FieldError::Contact),
        Field::Tags => Some(FieldError::Tags),
        Field::Arguments => Some(FieldError::Arguments),
        Field::Source | Field::Thumbnail | Field::Preview => None,
    }
}

/// The title and the description of one language as typed.
type Texts = (String, String);

/// The dialog's state: the typed fields, the texts of every language and where a save is.
pub struct EditDialog {
    link: ServiceLink,
    data: EditData,
    /// Whether the Portal is registered with the service: Save Theme needs it.
    connected: bool,
    /// What the theme had when the dialog opened, by language ([`DEFAULT`] included).
    base: BTreeMap<String, Texts>,
    /// The texts of the languages other than the chosen one, as typed; the chosen one is in the inputs.
    texts: BTreeMap<String, Texts>,
    /// The chosen language: a code or [`DEFAULT`].
    selected: String,
    select: Entity<SelectState<Vec<LangChoice>>>,
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    author: Entity<InputState>,
    contact: Entity<InputState>,
    tags: Entity<InputState>,
    arguments: Entity<InputState>,
    /// The texts of the four plain fields when the dialog opened.
    start_fields: [String; 4],
    errors: BTreeSet<Field>,
    saving: bool,
    failed: bool,
    dialog: Option<DialogId>,
    save_focus: FocusHandle,
    keep_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// The text of the tags field for a theme's tags: joined by commas, as the legacy edit showed them.
fn tags_text(tags: Option<&Vec<String>>) -> String {
    tags.map(|tags| tags.join(",")).unwrap_or_default()
}

impl EditDialog {
    fn new(data: EditData, link: ServiceLink, connected: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let line = |hint: &str, max: usize, window: &mut Window, cx: &mut Context<Self>| {
            let hint = tr(hint);
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    // WPF's MaxLength: an edit that would pass the limit is refused.
                    .validate(move |text, _| author::length(text) <= max)
            })
        };
        let title = line("Portal.ThemeEdit.ThemeTitle.Hint", TITLE_MAX, window, cx);
        let author = line("Portal.ThemeEdit.ThemeAuthor.Hint", AUTHOR_MAX, window, cx);
        let contact = line("Portal.ThemeEdit.ThemeContact.Hint", CONTACT_MAX, window, cx);
        let tags = line("Portal.ThemeEdit.ThemeTags.Hint", TAGS_TEXT_MAX, window, cx);
        let arguments = line("Portal.ThemeEdit.ThemeArguments.Hint", ARGUMENTS_MAX, window, cx);
        let description_hint = tr("Portal.ThemeEdit.ThemeDescription.Hint");
        let description = cx.new(|cx| TextareaState::new(window, cx).rows(3).placeholder(description_hint));

        let view = &data.view;
        let mut base = BTreeMap::new();
        base.insert(DEFAULT.to_owned(), (view.title.clone(), view.description.clone()));
        for (code, text) in view.localization.iter().flatten() {
            base.insert(code.clone(), (text.title.clone(), text.description.clone()));
        }
        // The select opens on the Portal's language when the theme has both texts for it, else on Default.
        let selected = Language::from_code(&data.ui_language)
            .map(|known| known.code().to_owned())
            .filter(|code| {
                base.get(code)
                    .is_some_and(|(title, description)| !title.trim().is_empty() && !description.trim().is_empty())
            })
            .unwrap_or_else(|| DEFAULT.to_owned());
        let start_fields = [
            view.author.clone(),
            view.contact.clone(),
            tags_text(view.tags.as_ref()),
            view.arguments.clone().unwrap_or_default(),
        ];
        let (first_title, first_description) = base.get(&selected).cloned().unwrap_or_default();
        title.update(cx, |state, cx| state.set_value(first_title, window, cx));
        description.update(cx, |state, cx| state.set_value(first_description, window, cx));
        for (state, text) in [&author, &contact, &tags, &arguments].into_iter().zip(&start_fields) {
            let text = text.clone();
            state.update(cx, |state, cx| state.set_value(text, window, cx));
        }

        let mut dialog = Self {
            link,
            connected,
            texts: base.clone(),
            base,
            selected,
            select: cx.new(|cx| SelectState::new(Vec::<LangChoice>::new(), None, window, cx)),
            title,
            description,
            author,
            contact,
            tags,
            arguments,
            start_fields,
            errors: BTreeSet::new(),
            saving: false,
            failed: false,
            dialog: None,
            save_focus: cx.focus_handle(),
            keep_focus: cx.focus_handle(),
            _subscriptions: Vec::new(),
            data,
        };
        let items = dialog.choices(cx);
        let index = items
            .iter()
            .position(|item| item.code == dialog.selected)
            .map(IndexPath::new);
        dialog.select = cx.new(|cx| SelectState::new(items, index, window, cx));

        let mut subscriptions = Vec::new();
        subscriptions.push(cx.subscribe_in(
            &dialog.select,
            window,
            |this, _, event: &SelectEvent<Vec<LangChoice>>, window, cx| {
                if let SelectEvent::Confirm(Some(code)) = event {
                    this.choose(code, window, cx);
                }
            },
        ));
        for (field, state) in [
            (Field::Title, &dialog.title),
            (Field::Author, &dialog.author),
            (Field::Contact, &dialog.contact),
            (Field::Tags, &dialog.tags),
            (Field::Arguments, &dialog.arguments),
        ] {
            subscriptions.push(
                cx.subscribe_in(state, window, move |this, _, event: &InputEvent, window, cx| {
                    this.on_input(field, event, window, cx);
                }),
            );
        }
        subscriptions.push(cx.subscribe_in(
            &dialog.description,
            window,
            |this, _, event: &InputEvent, window, cx| {
                this.on_input(Field::Description, event, window, cx);
            },
        ));
        dialog._subscriptions = subscriptions;
        dialog
    }

    /// The folder of the theme being edited.
    #[cfg(test)]
    pub fn data_folder(&self) -> &str {
        &self.data.folder
    }

    /// The type of the theme.
    fn kind(&self) -> WallpaperType {
        self.data.kind
    }

    /// The texts of every language as they are now: the buffers, with the chosen language read from the inputs.
    fn buffers(&self, cx: &App) -> BTreeMap<String, Texts> {
        let mut all = self.texts.clone();
        all.insert(
            self.selected.clone(),
            (
                self.title.read(cx).value().to_string(),
                self.description.read(cx).value().to_string(),
            ),
        );
        all
    }

    /// What the language `code` shows in the select now.
    fn status_in(&self, all: &BTreeMap<String, Texts>, code: &str) -> Status {
        let (title, description) = all.get(code).cloned().unwrap_or_default();
        match (title.trim().is_empty(), description.trim().is_empty()) {
            (true, true) => Status::Empty,
            (true, false) | (false, true) => Status::Partial,
            (false, false) => {
                if self.base.get(code) == Some(&(title, description)) {
                    Status::Complete
                } else {
                    Status::Changed
                }
            }
        }
    }

    #[cfg(test)]
    /// The status of `code` as the select shows it.
    pub fn status(&self, code: &str, cx: &App) -> Status {
        self.status_in(&self.buffers(cx), code)
    }

    /// The options of the select: Default, then the 25 languages in the order of the language list.
    fn choices(&self, cx: &App) -> Vec<LangChoice> {
        let all = self.buffers(cx);
        let mut items = vec![LangChoice {
            code: DEFAULT.to_owned(),
            name: tr("Portal.ThemeEdit.Localization"),
            status: self.status_in(&all, DEFAULT),
        }];
        for language in language::ALL {
            items.push(LangChoice {
                code: language.code().to_owned(),
                name: SharedString::from(language.name()),
                status: self.status_in(&all, language.code()),
            });
        }
        items
    }

    /// Shows the statuses of the languages again, keeping the chosen option.
    fn refresh_select(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (items, selected) = (self.choices(cx), self.selected.clone());
        self.select.update(cx, |state, cx| {
            state.set_items(items, window, cx);
            state.set_selected_value(&selected, window, cx);
        });
    }

    #[cfg(test)]
    /// The chosen language: its code, or none for Default.
    pub fn selected(&self) -> Option<&str> {
        (!self.selected.is_empty()).then_some(self.selected.as_str())
    }

    /// Chooses another language: what was typed stays in the buffers, the fields show the texts of the new one.
    fn choose(&mut self, code: &str, window: &mut Window, cx: &mut Context<Self>) {
        if code == self.selected || self.saving {
            return;
        }
        self.texts = self.buffers(cx);
        code.clone_into(&mut self.selected);
        let (title, description) = self.texts.get(code).cloned().unwrap_or_default();
        self.title.update(cx, |state, cx| state.set_value(title, window, cx));
        self.description
            .update(cx, |state, cx| state.set_value(description, window, cx));
        self.errors.remove(&Field::Title);
        self.errors.remove(&Field::Description);
        self.refresh_select(window, cx);
        cx.notify();
    }

    /// What the plain fields hold: the Default texts, whichever language is chosen.
    pub(crate) fn values(&self, cx: &App) -> Values {
        let (title, description) = self.buffers(cx).remove(DEFAULT).unwrap_or_default();
        Values {
            source: String::new(),
            title,
            description,
            author: self.author.read(cx).value().to_string(),
            contact: self.contact.read(cx).value().to_string(),
            tags: self.tags.read(cx).value().to_string(),
            arguments: self.arguments.read(cx).value().to_string(),
        }
    }

    /// Whether the rules refuse `field`: those of the Create dialog, and arguments of blanks only (the legacy edit refused them).
    fn refused(&self, field: Field, values: &Values) -> bool {
        match field {
            Field::Arguments if self.kind() != WallpaperType::Application => false,
            Field::Arguments => {
                field_invalid(self.kind(), values, field)
                    || (!values.arguments.is_empty() && values.arguments.trim().is_empty())
            }
            _ => field_invalid(self.kind(), values, field),
        }
    }

    /// Every plain field the rules refuse now, shown or not.
    fn invalid(&self, cx: &App) -> BTreeSet<Field> {
        let values = self.values(cx);
        [
            Field::Title,
            Field::Description,
            Field::Author,
            Field::Contact,
            Field::Tags,
            Field::Arguments,
        ]
        .into_iter()
        .filter(|field| self.refused(*field, &values))
        .collect()
    }

    /// The languages with only one of the two texts, in the order of the select: Default first.
    fn partial(&self, cx: &App) -> Vec<String> {
        let all = self.buffers(cx);
        std::iter::once(DEFAULT)
            .chain(language::ALL.iter().map(Language::code))
            .filter(|code| self.status_in(&all, code) == Status::Partial)
            .map(str::to_owned)
            .collect()
    }

    /// What a save would send; none while the tags text is not valid.
    pub fn current_view(&self, cx: &App) -> Option<ThemeEditView> {
        let all = self.buffers(cx);
        let (title, description) = all.get(DEFAULT).cloned().unwrap_or_default();
        let tags = author::parse_tags(&self.tags.read(cx).value()).ok()?;
        let arguments = self.arguments.read(cx).value().to_string();
        let localization: BTreeMap<String, LocalizedText> = language::ALL
            .iter()
            .filter_map(|language| {
                let (title, description) = all.get(language.code())?;
                (!title.trim().is_empty() && !description.trim().is_empty()).then(|| {
                    (
                        language.code().to_owned(),
                        LocalizedText {
                            title: title.clone(),
                            description: description.clone(),
                        },
                    )
                })
            })
            .collect();
        Some(ThemeEditView {
            title,
            description,
            author: self.author.read(cx).value().to_string(),
            contact: self.contact.read(cx).value().to_string(),
            tags: (!tags.is_empty()).then_some(tags),
            arguments: if self.kind() == WallpaperType::Application {
                (!arguments.is_empty()).then_some(arguments)
            } else {
                self.data.view.arguments.clone()
            },
            localization: (!localization.is_empty()).then_some(localization),
        })
    }

    /// Whether a save would change something.
    fn changed(&self, cx: &App) -> bool {
        self.current_view(cx).is_none_or(|view| view != self.data.view)
    }

    /// Whether anything was typed that the dialog opened without: closing then asks the discard question.
    pub fn dirty(&self, cx: &App) -> bool {
        let now = [
            self.author.read(cx).value().to_string(),
            self.contact.read(cx).value().to_string(),
            self.tags.read(cx).value().to_string(),
            self.arguments.read(cx).value().to_string(),
        ];
        now != self.start_fields || self.buffers(cx) != self.base_with_empties(cx)
    }

    /// The opening texts, with an empty entry for each language the buffers hold one for, so a language that was only visited is not a change.
    fn base_with_empties(&self, cx: &App) -> BTreeMap<String, Texts> {
        let mut base = self.base.clone();
        for (code, text) in self.buffers(cx) {
            if text == Texts::default() {
                base.entry(code).or_default();
            }
        }
        base
    }

    /// Whether Save Theme can be pressed: something changed, everything is valid, no language is half done and the service is there.
    pub fn can_save(&self, cx: &App) -> bool {
        !self.saving && self.connected && self.changed(cx) && self.invalid(cx).is_empty() && self.partial(cx).is_empty()
    }

    /// Whether a save is in flight.
    pub fn saving(&self) -> bool {
        self.saving
    }

    /// The fields that show an error.
    #[cfg(test)]
    pub fn errors(&self) -> &BTreeSet<Field> {
        &self.errors
    }

    /// A typed field changed or lost the focus.
    fn on_input(&mut self, field: Field, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                if matches!(field, Field::Title | Field::Description) {
                    self.refresh_select(window, cx);
                }
                // A field in error is checked again while it is typed into, so the error goes as soon as it is fixed.
                if self.errors.contains(&field) {
                    self.check(field, cx);
                }
                cx.notify();
            }
            InputEvent::Blur => self.check(field, cx),
            _ => {}
        }
    }

    /// Checks one field and shows or clears its error. The title and the description are checked while Default is chosen: another
    /// language may have both texts or none, and a half done one has its own line.
    fn check(&mut self, field: Field, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let default_text = matches!(field, Field::Title | Field::Description);
        let values = self.values(cx);
        if self.refused(field, &values) && (!default_text || self.selected.is_empty()) {
            self.errors.insert(field);
        } else {
            self.errors.remove(&field);
        }
        cx.notify();
    }

    /// Save Theme was pressed: the request goes to the service and the dialog waits for its answer.
    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_save(cx) {
            return;
        }
        let Some(edit) = self.current_view(cx) else {
            return;
        };
        let _ = window;
        self.saving = true;
        self.failed = false;
        self.link.send(PortalRequest::SaveTheme {
            folder: self.data.folder.clone(),
            edit,
        });
        cx.notify();
    }

    /// The answer of the service. Returns whether the library has to be scanned again.
    fn on_saved(&mut self, outcome: SaveOutcome, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.saving = false;
        match outcome {
            SaveOutcome::Saved { .. } | SaveOutcome::Missing => {
                self.close_now(window, cx);
                true
            }
            SaveOutcome::Invalid(error) => {
                self.failed = true;
                if let Some(field) = Field::of_error(error) {
                    self.errors.insert(field);
                }
                cx.notify();
                false
            }
            SaveOutcome::Failed => {
                self.failed = true;
                cx.notify();
                false
            }
        }
    }

    /// The link to the service came up or went down. A save in flight ends with the link: no answer comes any more.
    fn set_connected(&mut self, connected: bool, cx: &mut Context<Self>) {
        self.connected = connected;
        if !connected && self.saving {
            self.saving = false;
            self.failed = true;
        }
        cx.notify();
    }

    /// Closes the dialog at once, whatever was typed.
    fn close_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.set_global(EditOpen(None));
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    /// Close, Escape or a click outside: closes at once when nothing was typed, else asks to discard. Returns whether the dialog may close.
    fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.saving {
            return false;
        }
        if !self.dirty(cx) {
            return true;
        }
        self.ask_discard(window, cx);
        false
    }

    /// Opens "Discard your changes?" over the dialog.
    fn ask_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = cx.entity();
        let title = self.data.title.clone();
        let keep_focus = self.keep_focus.clone();
        let focus_pending = std::rc::Rc::new(std::cell::Cell::new(true));
        window.open_dialog(cx, move |dialog, window, _cx| {
            if focus_pending.replace(false) {
                let keep_focus = keep_focus.clone();
                window.on_next_frame(move |window, cx| window.focus(&keep_focus, cx));
            }
            let confirm = form.clone();
            let text = tr_with("Portal.ThemeEdit.Discard.Body", &[("title", &title)]);
            dialog
                .title(tr("Portal.ThemeEdit.Discard.Title"))
                .w(px(DIALOG_WIDTH))
                .child(body(
                    window,
                    [div()
                        .debug_selector(|| "edit-discard-body".to_owned())
                        .text_sm()
                        .child(text)
                        .into_any_element()],
                ))
                .footer(
                    footer()
                        .child(
                            div().debug_selector(|| "edit-discard-keep".to_owned()).child(
                                Button::new("edit-discard-keep")
                                    .outline()
                                    .label(tr("Portal.ThemeEdit.Discard.Keep"))
                                    .track_focus(&keep_focus)
                                    .on_click(|_, window, cx| window.close_dialog(cx)),
                            ),
                        )
                        .child(
                            div().debug_selector(|| "edit-discard-confirm".to_owned()).child(
                                Button::new("edit-discard-confirm")
                                    .danger()
                                    .label(tr("Portal.ThemeEdit.Discard.Confirm"))
                                    .on_click(move |_, window, cx| {
                                        window.close_dialog(cx);
                                        confirm.update(cx, |form, cx| form.close_now(window, cx));
                                    }),
                            ),
                        ),
                )
        });
        cx.notify();
    }

    /// Sets a typed field's text without any check, as a person typing would leave it (tests).
    #[cfg(test)]
    fn type_text(&mut self, field: Field, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.to_owned();
        match field {
            Field::Title => self.title.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Description => self
                .description
                .update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Author => self.author.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Contact => self.contact.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Tags => self.tags.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Arguments => self.arguments.update(cx, |state, cx| state.set_value(text, window, cx)),
            Field::Source | Field::Thumbnail | Field::Preview => {}
        }
        // set_value does not emit a change; a person's typing does.
        self.on_input(field, &InputEvent::Change, window, cx);
    }

    /// The input of a one-line field.
    fn line(&self, field: Field, state: &Entity<InputState>) -> AnyElement {
        Input::new(state)
            .bordered(!self.errors.contains(&field))
            .disabled(self.saving)
            .into_any_element()
    }

    /// One field: the shared block with this dialog's marks and the error of the field.
    fn block(&self, field: Field, max: usize, input: AnyElement, cx: &App) -> Div {
        let values = self.buffers(cx);
        let (title, description) = values.get(&self.selected).cloned().unwrap_or_default();
        let plain = self.values(cx);
        let count = author::length(match field {
            Field::Title => &title,
            Field::Description => &description,
            Field::Author => &plain.author,
            Field::Contact => &plain.contact,
            Field::Tags => &plain.tags,
            Field::Arguments => &plain.arguments,
            Field::Source | Field::Thumbnail | Field::Preview => "",
        });
        let error = self
            .errors
            .contains(&field)
            .then(|| refusal_of(field).map(|error| tr(error_key(error))))
            .flatten();
        field_block("edit", field, label_key(field), max, count, error, input, cx)
    }

    /// The line under the select: a language with only one of the two texts, or a Default without texts.
    fn incomplete_line(&self, cx: &App) -> Option<SharedString> {
        if let Some(code) = self.partial(cx).first() {
            let name = if code.is_empty() {
                tr("Portal.ThemeEdit.Localization")
            } else {
                Language::from_code(code)
                    .map_or_else(|| SharedString::from(code.clone()), |l| SharedString::from(l.name()))
            };
            return Some(tr_with("Portal.ThemeEdit.Incomplete", &[("language", &name)]));
        }
        let all = self.buffers(cx);
        (self.status_in(&all, DEFAULT) == Status::Empty && !self.selected.is_empty())
            .then(|| tr(error_key(FieldError::Title)))
    }

    /// The Localization select with its label, and the line under it.
    fn localization(&self, cx: &App) -> Div {
        let visible = px(VISIBLE_LANGUAGES as f32 * OPTION_HEIGHT + LIST_PADDING);
        v_flex()
            .w_full()
            .gap_1()
            .child(
                div()
                    .debug_selector(|| "edit-label-localization".to_owned())
                    .text_sm()
                    .child(tr("Portal.ThemeEdit.ThemeLocalization")),
            )
            .child(
                // A row, so the select stands at the start edge: the left in English, the right in Arabic and Hebrew.
                theme::row().w_full().child(
                    div()
                        .debug_selector(|| "edit-select".to_owned())
                        .w(px(SELECT_WIDTH))
                        .flex_shrink_0()
                        .child(Select::new(&self.select).disabled(self.saving).menu_max_h(visible)),
                ),
            )
            .children(
                self.incomplete_line(cx)
                    .map(|text| error_line(text, "edit-incomplete".to_owned(), cx)),
            )
    }
}

impl Render for EditDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let description = Textarea::new(&self.description)
            .h(px(DESCRIPTION_HEIGHT))
            .bordered(!self.errors.contains(&Field::Description))
            .disabled(self.saving)
            .into_any_element();
        let failed = self
            .failed
            .then(|| error_line(tr("Portal.ThemeEdit.Failed"), "edit-failed".to_owned(), cx));
        body(
            window,
            [v_flex()
                .debug_selector(|| "edit-form".to_owned())
                .w_full()
                .gap_4()
                .child(self.localization(cx))
                .child(self.block(Field::Title, TITLE_MAX, self.line(Field::Title, &self.title), cx))
                .child(self.block(Field::Description, DESCRIPTION_MAX, description, cx))
                .child(
                    theme::row()
                        .w_full()
                        .gap_4()
                        .items_start()
                        .child(div().w(px(COLUMN_WIDTH)).child(self.block(
                            Field::Author,
                            AUTHOR_MAX,
                            self.line(Field::Author, &self.author),
                            cx,
                        )))
                        .child(div().w(px(COLUMN_WIDTH)).child(self.block(
                            Field::Contact,
                            CONTACT_MAX,
                            self.line(Field::Contact, &self.contact),
                            cx,
                        ))),
                )
                .child(self.block(Field::Tags, TAGS_TEXT_MAX, self.line(Field::Tags, &self.tags), cx))
                .when(self.kind() == WallpaperType::Application, |form| {
                    form.child(self.block(
                        Field::Arguments,
                        ARGUMENTS_MAX,
                        self.line(Field::Arguments, &self.arguments),
                        cx,
                    ))
                })
                .children(failed)
                .into_any_element()],
        )
    }
}

/// The footer: the version note above Close and Save Theme. It follows the form.
pub struct EditFooter {
    form: Entity<EditDialog>,
    _observation: Subscription,
}

impl EditFooter {
    fn new(form: Entity<EditDialog>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&form, |_, _, cx| cx.notify());
        Self {
            form,
            _observation: observation,
        }
    }
}

impl Render for EditFooter {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (saving, can_save, focus, next) = {
            let form = self.form.read(cx);
            (
                form.saving(),
                form.can_save(cx),
                form.save_focus.clone(),
                author::increment_version(form.data.version),
            )
        };
        let muted = cx.theme().muted_foreground;
        let accent = cx.theme().primary_foreground;
        let (close_form, save_form) = (self.form.clone(), self.form.clone());
        let note = div()
            .debug_selector(|| "edit-version-note".to_owned())
            .w_full()
            .text_xs()
            .text_color(muted)
            .text_start()
            .child(tr_with(
                "Portal.ThemeEdit.VersionNote",
                &[("version", &next.to_string())],
            ));
        let label = if saving {
            theme::row()
                .gap_2()
                .items_center()
                .child(Spinner::new().with_size(px(16.)).color(accent))
                .child(tr("Portal.ThemeEdit.Save"))
                .into_any_element()
        } else {
            tr("Portal.ThemeEdit.Save").into_any_element()
        };
        v_flex().w_full().gap_2().child(note).child(
            footer()
                .child(
                    div().debug_selector(|| "edit-close".to_owned()).child(
                        Button::new("edit-close")
                            .outline()
                            .label(tr("Portal.ThemeEdit.Close"))
                            .disabled(saving)
                            .on_click(move |_, window, cx| {
                                let close = close_form.update(cx, |form, cx| form.request_close(window, cx));
                                if close {
                                    close_form.update(cx, |form, cx| form.close_now(window, cx));
                                }
                            }),
                    ),
                )
                .child(
                    div().debug_selector(|| "edit-save".to_owned()).child(
                        Button::new("edit-save")
                            .primary()
                            .child(label)
                            .disabled(!can_save)
                            .track_focus(&focus)
                            .on_click(move |_, window, cx| save_form.update(cx, |form, cx| form.submit(window, cx))),
                    ),
                ),
        )
    }
}

/// The Edit dialog that is open, if any: the Portal's event handler routes the service's answer to it.
#[derive(Default)]
struct EditOpen(Option<WeakEntity<EditDialog>>);

impl Global for EditOpen {}

/// The open dialog.
pub fn open_form(cx: &App) -> Option<Entity<EditDialog>> {
    cx.try_global::<EditOpen>()
        .and_then(|open| open.0.as_ref())
        .and_then(WeakEntity::upgrade)
}

/// Opens the Edit Theme dialog of `data`. With an Edit dialog open already nothing happens. `connected` is whether the Portal is registered
/// with the service (Save Theme needs it).
pub fn open(data: EditData, link: ServiceLink, connected: bool, window: &mut Window, cx: &mut App) {
    if open_form(cx).is_some() {
        return;
    }
    let kind = data.kind;
    let form = cx.new(|cx| EditDialog::new(data, link, connected, window, cx));
    let actions = cx.new(|cx| EditFooter::new(form.clone(), cx));
    cx.set_global(EditOpen(Some(form.downgrade())));
    let shown = form.clone();
    let id = window.open_dialog(cx, move |dialog, _window, _cx| {
        let (cancel_form, ok_form) = (shown.clone(), shown.clone());
        let chip = div()
            .debug_selector(|| "edit-chip".to_owned())
            .flex_none()
            .px_2()
            .rounded_md()
            .border_1()
            .text_xs()
            .child(tr(&format!("Portal.ThemeCreate.{}", type_key(kind))));
        dialog
            .title(
                theme::row()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .debug_selector(|| "edit-heading".to_owned())
                            .min_w_0()
                            .child(tr("Portal.ThemeEdit.Title")),
                    )
                    .child(chip),
            )
            .w(px(EDIT_WIDTH))
            .close_button(false)
            // Escape and a click outside close the dialog, after the discard question when something was typed.
            .on_cancel(move |_, window, cx| cancel_form.update(cx, |form, cx| form.request_close(window, cx)))
            // Enter never presses Save Theme unless the button holds the focus.
            .on_ok(move |_, window, cx| {
                ok_form.update(cx, |form, cx| {
                    if form.save_focus.is_focused(window) {
                        form.submit(window, cx);
                    }
                });
                false
            })
            .on_close(|_, _, cx| cx.set_global(EditOpen(None)))
            .child(shown.clone())
            .footer(actions.clone())
    });
    form.update(cx, |form, _| form.dialog = Some(id));
    // The title takes the focus once the dialog is drawn; closing the dialog gives the focus back to the control that opened it.
    let first = form.clone();
    window.on_next_frame(move |window, cx| {
        let handle = first.read(cx).title.focus_handle(cx);
        window.focus(&handle, cx);
    });
}

/// The service answered a save. With the dialog open it shows how it ended; returns whether the library has to be scanned again (the
/// theme was saved or is gone).
pub fn on_saved(folder: &str, outcome: SaveOutcome, window: &mut Window, cx: &mut App) -> bool {
    let reload = matches!(outcome, SaveOutcome::Saved { .. } | SaveOutcome::Missing);
    if let Some(form) = open_form(cx)
        && form.read(cx).data.folder == folder
    {
        form.update(cx, |form, cx| form.on_saved(outcome, window, cx));
    }
    reload
}

/// The link to the service came up or went down.
pub fn set_connected(connected: bool, cx: &mut App) {
    if let Some(form) = open_form(cx) {
        form.update(cx, |form, cx| form.set_connected(connected, cx));
    }
}

#[cfg(test)]
mod tests {
    use crossbeam_channel::Receiver;
    use gpui_kit::base::Root;
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::{
        AppContext as _, Bounds, Context, IntoElement, Modifiers, Pixels, Render, TestAppContext, VisualTestContext,
        Window, div, px, size,
    };
    use sucrose_core::{
        language::{Language, Source},
        theme::LocalizedText,
        version::LegacyVersion,
    };
    use sucrose_ipc::portal::{PortalRequest, SaveOutcome, ThemeEditView};

    use super::{EditData, Status, on_saved, open, open_form, set_connected};
    use crate::{
        dialogs::create::Field,
        i18n::{self, test_log},
        ipc::ServiceLink,
        theme,
    };
    use std::collections::BTreeMap;
    use sucrose_core::{author::FieldError, theme::WallpaperType};

    const FOLDER: &str = "AbCdEfGhIjKlMnOpQrStUvWxY";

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

    fn requests_of(requests: &Receiver<PortalRequest>) -> Vec<PortalRequest> {
        requests.try_iter().collect()
    }

    fn turkish(title: &str, description: &str) -> (String, LocalizedText) {
        (
            "TR".to_owned(),
            LocalizedText {
                title: title.to_owned(),
                description: description.to_owned(),
            },
        )
    }

    /// A theme of `kind` with the given localization, as the library would hand it over.
    fn data(kind: WallpaperType, localization: Vec<(String, LocalizedText)>, ui_language: &str) -> EditData {
        EditData {
            folder: FOLDER.to_owned(),
            title: "Rain at Night".to_owned(),
            kind,
            view: ThemeEditView {
                title: "Rain at Night".to_owned(),
                description: "A quiet theme".to_owned(),
                author: "An Author".to_owned(),
                contact: "https://example.com/me".to_owned(),
                tags: Some(vec!["rain".to_owned(), "night".to_owned()]),
                arguments: (kind == WallpaperType::Application).then(|| "--fast".to_owned()),
                localization: (!localization.is_empty()).then(|| localization.into_iter().collect::<BTreeMap<_, _>>()),
            },
            version: LegacyVersion::new(1, 0, 0, 9),
            ui_language: ui_language.to_owned(),
        }
    }

    fn open_with(window: &mut VisualTestContext, link: &ServiceLink, data: EditData, connected: bool) {
        let link = link.clone();
        window.update(|window, cx| open(data, link, connected, window, cx));
        draw(window);
    }

    fn form(window: &mut VisualTestContext) -> gpui_kit::Entity<super::EditDialog> {
        window.update(|_, cx| open_form(cx)).expect("the dialog is open")
    }

    fn type_in(window: &mut VisualTestContext, field: Field, text: &str) {
        let form = form(window);
        window.update(|window, cx| form.update(cx, |form, cx| form.type_text(field, text, window, cx)));
        draw(window);
    }

    fn choose(window: &mut VisualTestContext, code: &str) {
        let form = form(window);
        window.update(|window, cx| form.update(cx, |form, cx| form.choose(code, window, cx)));
        draw(window);
    }

    fn status(window: &mut VisualTestContext, code: &str) -> Status {
        let form = form(window);
        window.update(|_, cx| form.read(cx).status(code, cx))
    }

    fn can_save(window: &mut VisualTestContext) -> bool {
        let form = form(window);
        window.update(|_, cx| form.read(cx).can_save(cx))
    }

    fn shown(window: &mut VisualTestContext) -> (String, String) {
        let form = form(window);
        window.update(|_, cx| {
            let form = form.read(cx);
            (
                form.title.read(cx).value().to_string(),
                form.description.read(cx).value().to_string(),
            )
        })
    }

    fn close_and_forget(window: &mut VisualTestContext) {
        click(window, "edit-close");
        assert!(!dialog_open(window), "the dialog closed (nothing was typed)");
    }

    #[gpui_kit::test]
    fn edit_select_opens_on_the_ui_language_when_complete_else_default(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("TR", cx);
        // Turkish is complete and the Portal speaks Turkish: the select opens on it and the fields show its texts.
        open_with(
            window,
            &link,
            data(
                WallpaperType::Web,
                vec![turkish("Gece Yağmuru", "Sakin bir tema")],
                "tr",
            ),
            true,
        );
        assert_eq!(
            form(window).read_with(window, |form, _| form.selected().map(str::to_owned)),
            Some("TR".to_owned())
        );
        assert_eq!(shown(window), ("Gece Yağmuru".to_owned(), "Sakin bir tema".to_owned()));
        assert!(
            has(window, "edit-select") && has(window, "edit-chip"),
            "the select and the type chip are drawn"
        );
        close_and_forget(window);

        // Only a title in Turkish: not complete, so the select opens on Default.
        open_with(
            window,
            &link,
            data(WallpaperType::Web, vec![turkish("Gece Yağmuru", "")], "tr"),
            true,
        );
        assert_eq!(
            form(window).read_with(window, |form, _| form.selected().map(str::to_owned)),
            None
        );
        assert_eq!(shown(window), ("Rain at Night".to_owned(), "A quiet theme".to_owned()));
        close_and_forget(window);

        // No Turkish texts at all, or another language than the Portal's: Default.
        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "tr"), true);
        assert_eq!(
            form(window).read_with(window, |form, _| form.selected().map(str::to_owned)),
            None
        );
        close_and_forget(window);
        open_with(
            window,
            &link,
            data(
                WallpaperType::Web,
                vec![turkish("Gece Yağmuru", "Sakin bir tema")],
                "de",
            ),
            true,
        );
        assert_eq!(
            form(window).read_with(window, |form, _| form.selected().map(str::to_owned)),
            None
        );
        // Default is the first item and the 25 languages follow it: 26 options.
        assert_eq!(
            form(window).read_with(window, |form, cx| form.choices(cx).len()),
            1 + sucrose_core::language::ALL.len()
        );
        assert_eq!(
            form(window).read_with(window, |form, cx| form.choices(cx)[0].code.clone()),
            "",
            "Default is first"
        );
    }

    #[test]
    fn edit_data_shows_a_known_code_in_any_case_and_hides_unknown_ones() {
        let info = sucrose_core::theme::parse_info(
            r#"{"AppVersion":"1.0.0.0","Title":"T","Thumbnail":"t","Preview":"p","Type":2,"Source":"s",
            "Localization":{"tr":{"Title":"Küçük","Description":"d1"},"XX":{"Title":"x","Description":"y"},
            "DE":{"Title":"Upper","Description":"d2"},"de":{"Title":"Lower","Description":"d3"}}}"#,
        )
        .expect("the description parses");
        let theme = sucrose_core::library::LibraryTheme {
            folder: FOLDER.to_owned(),
            dir: std::path::PathBuf::new(),
            info,
            thumbnail: std::path::PathBuf::new(),
            preview: std::path::PathBuf::new(),
            compatibility: sucrose_core::library::Compatibility::Compatible,
            created: None,
            modified: None,
            index: Vec::new(),
        };
        let data = EditData::from_theme(&theme, "en");
        let shown = data.view.localization.expect("languages are shown");
        let codes: Vec<&str> = shown.keys().map(String::as_str).collect();
        assert_eq!(
            codes,
            ["DE", "TR"],
            "an unknown key is not shown, a lower case known one is shown as upper case"
        );
        assert_eq!(shown["TR"].title, "Küçük");
        assert_eq!(
            shown["DE"].title, "Upper",
            "the exact spelling wins over another letter case"
        );
    }

    #[gpui_kit::test]
    fn edit_statuses_follow_the_texts(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        let mut localization = vec![turkish("Gece Yağmuru", "Sakin bir tema")];
        localization.push((
            "DE".to_owned(),
            LocalizedText {
                title: "Regen".to_owned(),
                description: String::new(),
            },
        ));
        open_with(window, &link, data(WallpaperType::Web, localization, "en"), true);
        assert_eq!(status(window, ""), Status::Complete, "Default is as the theme has it");
        assert_eq!(status(window, "TR"), Status::Complete);
        assert_eq!(status(window, "DE"), Status::Partial, "only a title");
        assert_eq!(status(window, "FR"), Status::Empty, "no texts");

        // A new language with both texts is a change, and so is an edit of an existing one.
        choose(window, "FR");
        type_in(window, Field::Title, "Pluie");
        assert_eq!(status(window, "FR"), Status::Partial, "a title alone is not enough");
        type_in(window, Field::Description, "Un thème calme");
        assert_eq!(status(window, "FR"), Status::Changed);
        choose(window, "TR");
        type_in(window, Field::Title, "Yağmur");
        assert_eq!(status(window, "TR"), Status::Changed);
        type_in(window, Field::Title, "Gece Yağmuru");
        assert_eq!(
            status(window, "TR"),
            Status::Complete,
            "typing the old text back is no change"
        );
        // Clearing both texts of a language leaves it empty again (the legacy edit drops it).
        choose(window, "FR");
        type_in(window, Field::Title, "");
        type_in(window, Field::Description, "");
        assert_eq!(status(window, "FR"), Status::Empty);
        // Texts of blanks count as no text.
        type_in(window, Field::Title, "   ");
        assert_eq!(status(window, "FR"), Status::Empty);
    }

    #[gpui_kit::test]
    fn edit_changing_the_language_keeps_what_was_typed(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "en"), true);
        choose(window, "TR");
        assert_eq!(
            shown(window),
            (String::new(), String::new()),
            "a language without texts starts empty"
        );
        type_in(window, Field::Title, "Başlık");
        choose(window, "DE");
        type_in(window, Field::Title, "Titel");
        choose(window, "");
        assert_eq!(shown(window), ("Rain at Night".to_owned(), "A quiet theme".to_owned()));
        choose(window, "TR");
        assert_eq!(shown(window).0, "Başlık", "what was typed for Turkish is still there");
        choose(window, "DE");
        assert_eq!(shown(window).0, "Titel");
    }

    #[gpui_kit::test]
    fn edit_save_is_disabled_until_a_valid_change(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_with(window, &link, data(WallpaperType::Application, Vec::new(), "en"), true);
        assert!(!can_save(window), "nothing changed");
        assert!(
            has(window, "edit-arguments"),
            "an Application theme has the Arguments field"
        );

        type_in(window, Field::Author, "Someone Else");
        assert!(can_save(window), "a valid change");
        type_in(window, Field::Contact, "not a contact");
        assert!(!can_save(window), "an invalid field blocks");
        assert!(
            form(window).read_with(window, |form, _| form.errors().is_empty()),
            "no error is shown before the field is left"
        );
        type_in(window, Field::Contact, "someone@example.com");
        assert!(can_save(window));
        type_in(window, Field::Author, "An Author");
        type_in(window, Field::Contact, "https://example.com/me");
        assert!(!can_save(window), "back to what the theme has: no change");
        // Arguments of blanks only are refused, as the legacy edit refused them.
        type_in(window, Field::Arguments, "   ");
        assert!(!can_save(window));
        type_in(window, Field::Arguments, "");
        assert!(can_save(window), "empty arguments are saved as none");
        type_in(window, Field::Tags, "a,b,c,d,e,f");
        assert!(!can_save(window), "six tags");
        type_in(window, Field::Tags, "rain,night");
        assert!(can_save(window));
        type_in(window, Field::Title, "");
        assert!(!can_save(window), "Default needs a title");
        type_in(window, Field::Title, "Rain at Night");
        assert!(can_save(window));

        // Without the service nothing can be saved.
        window.update(|_, cx| set_connected(false, cx));
        draw(window);
        assert!(!can_save(window));
        window.update(|_, cx| set_connected(true, cx));
        draw(window);
        assert!(can_save(window));

        // Save Theme sends one request with what the dialog holds.
        assert!(requests_of(&requests).is_empty(), "nothing is sent before the click");
        click(window, "edit-save");
        let sent = requests_of(&requests);
        let [PortalRequest::SaveTheme { folder, edit }] = sent.as_slice() else {
            panic!("one SaveTheme: {sent:?}");
        };
        assert_eq!(folder, FOLDER);
        assert_eq!(edit.arguments, None);
        assert_eq!(edit.title, "Rain at Night");
        assert_eq!(edit.tags, Some(vec!["rain".to_owned(), "night".to_owned()]));
        assert!(form(window).read_with(window, |form, _| form.saving()));
        assert!(!can_save(window), "the button waits for the answer");
        click(window, "edit-save");
        assert!(requests_of(&requests).is_empty(), "a second click sends nothing");
    }

    #[gpui_kit::test]
    fn edit_an_incomplete_language_blocks_save_with_its_line(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "en"), true);
        assert!(!has(window, "edit-incomplete"));
        choose(window, "DE");
        type_in(window, Field::Title, "Regen");
        assert!(!can_save(window), "a title without a description blocks");
        assert!(
            has(window, "edit-incomplete"),
            "the line says which language needs both"
        );
        test_log::start();
        draw(window);
        let log = test_log::take();
        let line = log
            .iter()
            .rev()
            .find(|(key, _)| key == "Portal.ThemeEdit.Incomplete")
            .map(|(_, text)| text.clone())
            .expect("the incomplete line was drawn");
        assert!(
            line.contains("Deutsch") && line.contains("Add both a title and a description"),
            "{line}"
        );
        type_in(window, Field::Description, "Ein ruhiges Thema");
        assert!(!has(window, "edit-incomplete"));
        assert!(can_save(window), "both texts: Save Theme is on");
        // Clearing the title instead leaves the language empty, which is fine too.
        type_in(window, Field::Title, "");
        assert!(has(window, "edit-incomplete"));
        type_in(window, Field::Description, "");
        assert!(!can_save(window), "nothing is left to save");
        assert!(!has(window, "edit-incomplete"));
    }

    #[gpui_kit::test]
    fn edit_discard_question_on_close_with_changes(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "en"), true);
        // Visiting a language and changing nothing is no change: Close closes at once.
        choose(window, "TR");
        click(window, "edit-close");
        assert!(!dialog_open(window), "no changes: no question");

        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "en"), true);
        type_in(window, Field::Author, "Someone Else");
        click(window, "edit-close");
        assert!(
            dialog_open(window) && has(window, "edit-discard-body"),
            "the question is open"
        );
        test_log::start();
        draw(window);
        assert!(has(window, "edit-discard-confirm") && has(window, "edit-discard-keep"));
        // Keep Editing closes only the question.
        click(window, "edit-discard-keep");
        assert!(
            !has(window, "edit-discard-body") && has(window, "edit-form"),
            "the form is still there"
        );
        // Escape asks again.
        click(window, "edit-author");
        window.simulate_keystrokes("escape");
        draw(window);
        assert!(has(window, "edit-discard-body"), "Escape asks the question too");
        let title = window.update(|_, cx| form_title(cx));
        assert_eq!(title, "Rain at Night");
        click(window, "edit-discard-confirm");
        assert!(!dialog_open(window), "Discard Changes closes both dialogs");
        assert!(open_form_is_none(window));
        assert!(requests_of(&requests).is_empty(), "nothing was sent");

        // Nothing is lost when Escape comes with no change: it closes at once.
        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "en"), true);
        window.simulate_keystrokes("escape");
        assert!(!dialog_open(window));
    }

    fn form_title(cx: &gpui_kit::App) -> String {
        open_form(cx).expect("open").read(cx).data.title.clone()
    }

    fn open_form_is_none(window: &mut VisualTestContext) -> bool {
        window.update(|_, cx| open_form(cx)).is_none()
    }

    #[gpui_kit::test]
    fn edit_saved_reloads_and_closes(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        let answer = |window: &mut VisualTestContext, outcome: SaveOutcome| {
            let reload = window.update(|window, cx| on_saved(FOLDER, outcome, window, cx));
            draw(window);
            reload
        };

        // A failed save keeps the dialog open, says so, and the button is back.
        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "en"), true);
        type_in(window, Field::Author, "Someone Else");
        click(window, "edit-save");
        assert!(form(window).read_with(window, |form, _| form.saving()));
        assert!(!answer(window, SaveOutcome::Failed), "a failed save does not reload");
        assert!(
            dialog_open(window) && has(window, "edit-failed"),
            "the line says the changes are still here"
        );
        assert!(can_save(window), "Try again is possible");
        assert_eq!(
            form(window).read_with(window, |form, cx| form.values(cx).author),
            "Someone Else",
            "what was typed is kept"
        );
        // A refusal of the service shows the field's error as well.
        click(window, "edit-save");
        assert!(!answer(window, SaveOutcome::Invalid(FieldError::Author)));
        assert!(dialog_open(window) && has(window, "edit-error-author"));
        let _ = requests_of(&requests);

        // Saved: the library is scanned again and the dialog is gone, without the discard question.
        type_in(window, Field::Author, "Third Author");
        click(window, "edit-save");
        assert!(
            answer(
                window,
                SaveOutcome::Saved {
                    version: "1.0.1.0".to_owned()
                }
            ),
            "a saved theme reloads the library"
        );
        assert!(!dialog_open(window), "the dialog closed");
        assert!(!has(window, "edit-discard-body"));

        // A theme that was deleted meanwhile: the dialog goes and the library is scanned again.
        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "en"), true);
        type_in(window, Field::Author, "Someone Else");
        click(window, "edit-save");
        assert!(answer(window, SaveOutcome::Missing));
        assert!(!dialog_open(window));

        // The answer for another folder is not this dialog's.
        open_with(window, &link, data(WallpaperType::Web, Vec::new(), "en"), true);
        let other = window.update(|window, cx| on_saved("SomeOtherFolderName1234567", SaveOutcome::Failed, window, cx));
        assert!(!other);
        assert!(!has(window, "edit-failed"));
        // Losing the service ends the wait.
        type_in(window, Field::Author, "Someone Else");
        click(window, "edit-save");
        window.update(|_, cx| set_connected(false, cx));
        draw(window);
        assert!(!form(window).read_with(window, |form, _| form.saving()));
        assert!(has(window, "edit-failed"));
    }

    #[gpui_kit::test]
    fn edit_every_text_resolves(cx: &mut TestAppContext) {
        cx.update(|cx| i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx));
        // Every key the dialog names, read from its source, has an English text.
        let production = include_str!("edit.rs")
            .split("\n#[cfg(test)]\nmod tests")
            .next()
            .expect("the production part");
        let mut keys: Vec<String> = Vec::new();
        for part in production.split("\"Portal.ThemeEdit.").skip(1) {
            if let Some(name) = part.split('"').next() {
                keys.push(format!("Portal.ThemeEdit.{name}"));
            }
        }
        keys.push("Portal.LibraryCard.MenuEdit".to_owned());
        for needed in [
            "Portal.ThemeEdit.Title",
            "Portal.ThemeEdit.Save",
            "Portal.ThemeEdit.Close",
            "Portal.ThemeEdit.Localization",
            "Portal.ThemeEdit.Discard.Title",
            "Portal.ThemeEdit.Discard.Body",
            "Portal.ThemeEdit.Discard.Confirm",
            "Portal.ThemeEdit.Discard.Keep",
            "Portal.ThemeEdit.Incomplete",
            "Portal.ThemeEdit.VersionNote",
            "Portal.ThemeEdit.Failed",
            "Portal.ThemeEdit.ThemeTitle.Hint",
        ] {
            assert!(keys.iter().any(|key| key == needed), "{needed} is used by the code");
        }
        for key in &keys {
            let text = i18n::tr(key);
            assert!(
                !text.is_empty() && text.as_ref() != key.as_str(),
                "{key} has an English text"
            );
        }
        // The texts with placeholders fill them.
        let body = i18n::tr_with("Portal.ThemeEdit.Discard.Body", &[("title", "A Title")]);
        assert_eq!(body.as_ref(), "The changes to A Title haven't been saved.");
        let incomplete = i18n::tr_with("Portal.ThemeEdit.Incomplete", &[("language", "Deutsch")]);
        assert_eq!(
            incomplete.as_ref(),
            "Add both a title and a description for Deutsch, or clear both."
        );
        let note = i18n::tr_with("Portal.ThemeEdit.VersionNote", &[("version", "1.0.1.0")]);
        assert_eq!(note.as_ref(), "Saving raises the theme version to 1.0.1.0.");
        assert_eq!(i18n::tr("Portal.LibraryCard.MenuEdit").as_ref(), "Edit Theme");
        assert_eq!(i18n::tr("Portal.ThemeEdit.Save").as_ref(), "Save Theme");
    }

    /// The parts of the dialog the mirroring test compares, in `code`, and the text the discard question drew.
    fn parts(code: &str, title: &str, cx: &mut TestAppContext) -> ([Bounds<Pixels>; 7], String) {
        let (window, link, _requests) = window(code, cx);
        let mut view = data(WallpaperType::Web, Vec::new(), "en");
        view.title = title.to_owned();
        view.view.title = title.to_owned();
        open_with(window, &link, view, true);
        let parts = [
            bounds(window, "edit-heading"),
            bounds(window, "edit-chip"),
            bounds(window, "edit-label-title"),
            bounds(window, "edit-counter-title"),
            bounds(window, "edit-close"),
            bounds(window, "edit-save"),
            bounds(window, "edit-select"),
        ];
        // Typing makes the dialog ask before it closes; the question names the theme by its own title.
        type_in(window, Field::Author, "Someone Else");
        test_log::start();
        click(window, "edit-close");
        let log = test_log::take();
        let body = log
            .iter()
            .rev()
            .find(|(key, _)| key == "Portal.ThemeEdit.Discard.Body")
            .map(|(_, text)| text.clone())
            .expect("the question was drawn");
        click(window, "edit-discard-confirm");
        (parts, body)
    }

    #[gpui_kit::test]
    fn rtl_edit_mirrors_and_draws_a_theme_title_in_its_own_direction(cx: &mut TestAppContext) {
        let arabic = "عنوان السمة";
        let [heading, chip, label, counter, close, save, select] = parts("EN", arabic, cx).0;
        assert!(
            heading.right() <= chip.left(),
            "English: the heading, then the type chip"
        );
        assert!(
            label.right() <= counter.left(),
            "English: the counter at the right end of the label line"
        );
        assert!(close.right() <= save.left(), "English: Close, then Save Theme");
        assert!(
            select.left() <= label.left() + px(1.),
            "English: the select starts at the left edge"
        );

        for code in ["AR", "HE"] {
            let ([heading, chip, label, counter, close, save, select], body) = parts(code, arabic, cx);
            assert!(
                chip.right() <= heading.left(),
                "{code}: the chip at the start (right) side of the heading"
            );
            assert!(
                counter.right() <= label.left(),
                "{code}: the counter at the left end of the label line"
            );
            assert!(
                close.right() <= save.left(),
                "{code}: the primary action stays at the right edge, after Close"
            );
            assert!(
                select.right() >= label.right() - px(1.),
                "{code}: the select starts at the right edge"
            );
            // The title is a text of its own: in a right-to-left sentence it is isolated, in its own direction.
            assert!(body.contains(arabic), "{code}: {body}");
            let isolated = body
                .chars()
                .any(|c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
            assert!(
                isolated,
                "{code}: the theme's title is embedded in its own direction: {body:?}"
            );
        }
        // In the language of the title no isolate is needed, and the title is whole in the English question too.
        assert!(parts("EN", arabic, cx).1.contains(arabic));
    }
}
