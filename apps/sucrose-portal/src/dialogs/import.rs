//! The Theme Import dialog (UI-SPEC "Import dialog", E10, Round C, THEM-04): the user picks .zip themes from the more menu, the
//! Portal sends the paths to the service, and the dialog lists one row per file as the service reports it, in the order the
//! files were picked: the file name over its result (Imported, the duplicate line, the legacy CompatibilityType text or the
//! location error), a summary above and the collapsible Reason Descriptions below. The Portal never reads or unpacks an
//! archive itself (T-05-89); it only sends the paths.
//!
//! One request is one frame, so a pick is split by count (at most [MAX_IMPORT_FILES]) and by the encoded size of the
//! request ([split_requests]). The service answers each request with its own rows (numbered from 0) and its own
//! ImportDone, one request after the other, so the dialog keeps the sent requests in a queue and turns the number of a row
//! into its place in the whole list. A second pick while one runs joins the open dialog.
//!
//! Close is disabled and Escape and a click outside are blocked while a request is open; when the link to the service ends,
//! the dialog stops waiting ([on_disconnected]).

use std::{cell::RefCell, collections::VecDeque, path::PathBuf, rc::Rc};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_core::archive::CompatibilityType;
use sucrose_ipc::{
    frame::{MAX_FRAME, encoded_len},
    portal::{ImportOutcome, MAX_IMPORT_FILES, PortalRequest},
};

use super::{body, footer};
use crate::{
    i18n::{composed_line, isolated_value, tr, tr_with},
    ipc::ServiceLink,
    theme::{self, Mirror as _, own_direction},
};

/// Width of the dialog (UI-SPEC Layout "Theme dialogs", Import).
pub const IMPORT_WIDTH: f32 = 560.0;
/// The most the result list takes before it scrolls.
const LIST_MAX_HEIGHT: f32 = 320.0;
/// The least a row takes; a wrapped message grows it.
const ROW_MIN_HEIGHT: f32 = 48.0;
/// A file name longer than this many characters is cut in the middle.
const NAME_CHARS: usize = 44;

/// `name` cut in the middle with an ellipsis when it has more than [NAME_CHARS] characters: the start and the end (the
/// extension) stay readable, whole characters only.
pub fn middle_ellipsis(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= NAME_CHARS {
        return name.to_owned();
    }
    let kept = NAME_CHARS - 1;
    let tail = kept / 3;
    let head = kept - tail;
    let mut cut: String = chars[..head].iter().collect();
    cut.push('\u{2026}');
    cut.extend(&chars[chars.len() - tail..]);
    cut
}

/// The paths of one pick as the requests that carry them: in the order picked, each with at most [MAX_IMPORT_FILES] paths
/// and as many as fit one frame. A path that does not fit a frame even alone cannot be sent and is left out (logged).
pub fn split_requests(paths: Vec<String>) -> Vec<Vec<String>> {
    let limit = MAX_FRAME as usize;
    // The request around an empty list; each path adds its own length mark and bytes. A list of at most 100 paths keeps a
    // one byte count, so the sum is the encoded length of the request (the test compares it with `encoded_len`).
    let base = encoded_len(&PortalRequest::ImportThemes { paths: Vec::new() }).unwrap_or(limit);
    let mut requests: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut size = base;
    for path in paths {
        let Ok(cost) = encoded_len(&path) else {
            continue;
        };
        if base + cost > limit {
            tracing::warn!(
                bytes = path.len(),
                "a picked file has a path that does not fit one request, left out"
            );
            continue;
        }
        if !current.is_empty() && (current.len() >= MAX_IMPORT_FILES || size + cost > limit) {
            requests.push(std::mem::take(&mut current));
            size = base;
        }
        size += cost;
        current.push(path);
    }
    if !current.is_empty() {
        requests.push(current);
    }
    requests
}

/// A request that was sent and is not answered with its ImportDone yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Batch {
    /// How many files it holds.
    count: usize,
    /// The place of its first file in the whole list.
    offset: usize,
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The file name (never the path).
    pub file: String,
    /// Where the file is.
    pub outcome: ImportOutcome,
}

/// What the open dialog shows: the rows reported so far, the requests still open and the state of the Reason Descriptions.
#[derive(Debug, Default)]
pub struct ImportDialog {
    rows: Vec<Row>,
    batches: VecDeque<Batch>,
    /// How many files all the requests hold.
    asked: usize,
    reasons_open: bool,
}

impl ImportDialog {
    /// A request of `count` files was sent.
    fn add_batch(&mut self, count: usize) {
        self.batches.push_back(Batch {
            count,
            offset: self.asked,
        });
        self.asked += count;
    }

    /// Whether a request is still open: the dialog cannot be closed.
    pub fn running(&self) -> bool {
        !self.batches.is_empty()
    }

    /// The rows, in the order the files were picked.
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// How many files became themes.
    pub fn imported(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| matches!(row.outcome, ImportOutcome::Imported { .. }))
            .count()
    }

    /// A report of the service for the file `index` of the request that is answered now. Without an open request the report
    /// is not ours (the dialog was never opened for it) and is ignored.
    pub fn on_row(&mut self, index: u32, file: String, outcome: ImportOutcome) {
        let Some(batch) = self.batches.front() else {
            return;
        };
        let index = index as usize;
        if index >= batch.count {
            tracing::debug!(
                index,
                count = batch.count,
                "an import row outside its request was ignored"
            );
            return;
        }
        let place = batch.offset + index;
        let row = Row { file, outcome };
        match self.rows.get_mut(place) {
            Some(slot) => *slot = row,
            None => self.rows.push(row),
        }
    }

    /// The service ended the request it answers now. `true` when that request imported a theme, so the library has to be
    /// scanned again.
    pub fn on_done(&mut self, imported: u32) -> bool {
        self.batches.pop_front();
        imported > 0
    }

    /// The link to the service ended: no answer comes any more, so the dialog stops waiting and Close works.
    pub fn on_disconnected(&mut self) {
        self.batches.clear();
    }

    /// The codes that occurred, once each, in the order of their first row: the Reason Descriptions list.
    pub fn reasons(&self) -> Vec<CompatibilityType> {
        let mut codes: Vec<CompatibilityType> = Vec::new();
        for row in &self.rows {
            if let ImportOutcome::Refused(code) = row.outcome
                && !codes.contains(&code)
            {
                codes.push(code);
            }
        }
        codes
    }

    /// Whether the run ended and no file became a theme: the dialog says so.
    pub fn nothing_imported(&self) -> bool {
        !self.running() && self.asked > 0 && self.imported() == 0
    }

    /// The summary line: how far the run is, or how many themes were imported.
    pub fn summary(&self) -> SharedString {
        let total = self.asked.to_string();
        if self.running() {
            let place = self.rows.len().clamp(1, self.asked.max(1)).to_string();
            tr_with("Portal.ThemeImport.SummaryRunning", &[("n", &place), ("total", &total)])
        } else {
            tr_with(
                "Portal.ThemeImport.Summary",
                &[("ok", &self.imported().to_string()), ("total", &total)],
            )
        }
    }
}

/// The key of the text of a legacy code.
pub fn code_key(code: CompatibilityType) -> String {
    format!("Portal.Enum.CompatibilityType.{}", code.legacy_name())
}

/// The message under a file name.
fn message(outcome: &ImportOutcome) -> Option<SharedString> {
    match outcome {
        ImportOutcome::Running => None,
        ImportOutcome::Imported { duplicate: false, .. } => Some(tr("Portal.ThemeImport.Imported")),
        ImportOutcome::Imported { duplicate: true, .. } => Some(tr("Portal.ThemeImport.Duplicate")),
        ImportOutcome::Refused(code) => Some(tr(&code_key(*code))),
        ImportOutcome::LocationError => Some(tr("Portal.ThemeImport.LocationError")),
    }
}

/// One line of the Reason Descriptions: the code name as a left-to-right run, then its text (UI-SPEC Mixed-direction text).
pub fn reason_line(code: CompatibilityType) -> String {
    composed_line(&format!(
        "{}: {}",
        isolated_value(code.legacy_name()),
        tr(&code_key(code))
    ))
}

/// The dialog that is open, if any; the Portal's event handler reads it to route the service's reports.
#[derive(Default)]
struct Open(Option<Rc<RefCell<ImportDialog>>>);

impl Global for Open {}

/// The open dialog, when one is waiting for the service.
fn open_dialog_state(cx: &App) -> Option<Rc<RefCell<ImportDialog>>> {
    cx.try_global::<Open>().and_then(|open| open.0.clone())
}

/// The ⋮ menu's Import Theme: the native picker opens for several files (GPUI's picker takes no file filter, so a wrong file
/// gets its Extension row from the service) and the chosen files are imported. A cancelled picker does nothing.
pub fn pick_and_import(link: ServiceLink, window: &mut Window, cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: true,
        prompt: Some(tr("Portal.ThemeImport.PickerTitle")),
    });
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            cx.update(|window, cx| open_import(paths, link, window, cx)).ok();
        })
        .detach();
}

/// Imports `paths` (the seam the picker and a later drop hand their files to): the Theme Import dialog opens, or the open one
/// takes the new rows after its own, and the paths go to the service in requests the frame can carry. Paths that are not
/// text are left out.
pub fn open_import(paths: Vec<PathBuf>, link: ServiceLink, window: &mut Window, cx: &mut App) {
    let texts: Vec<String> = paths
        .into_iter()
        .filter_map(|path| {
            let text = path.to_str().map(str::to_owned);
            if text.is_none() {
                tracing::info!("a picked file with a name that is not text was left out of the import");
            }
            text
        })
        .collect();
    let requests = split_requests(texts);
    if requests.is_empty() {
        return;
    }
    // With the link down the requests would be dropped and the dialog would wait for answers that never come.
    if !super::link_up(cx) {
        crate::toast::show_error(tr("Portal.LibraryDrop.Disconnected"), window, cx);
        return;
    }
    // A dialog that waits for the service takes the new files; a finished one (closed with Escape) is replaced.
    let running = open_dialog_state(cx).filter(|state| state.borrow().running());
    let state = running.clone().unwrap_or_default();
    for request in &requests {
        state.borrow_mut().add_batch(request.len());
    }
    if running.is_some() {
        window.refresh();
    } else {
        cx.set_global(Open(Some(Rc::clone(&state))));
        show(&state, link.clone(), window, cx);
    }
    for paths in requests {
        link.send(PortalRequest::ImportThemes { paths });
    }
}

/// Whether a Theme Import dialog waits for the service: a drop while it does joins that dialog (05-50).
pub fn is_running(cx: &App) -> bool {
    open_dialog_state(cx).is_some_and(|state| state.borrow().running())
}

/// The service reported where a file of the open request is. With no dialog open the report is ignored.
pub fn on_row(index: u32, file: String, outcome: ImportOutcome, window: &mut Window, cx: &mut App) {
    let Some(state) = open_dialog_state(cx) else {
        return;
    };
    state.borrow_mut().on_row(index, file, outcome);
    window.refresh();
}

/// The service ended a request. `true` when it imported a theme: the caller scans the library again.
pub fn on_done(imported: u32, window: &mut Window, cx: &mut App) -> bool {
    let Some(state) = open_dialog_state(cx) else {
        return false;
    };
    let reload = state.borrow_mut().on_done(imported);
    window.refresh();
    reload
}

/// The link to the service ended: an open dialog stops waiting.
pub fn on_disconnected(window: &mut Window, cx: &mut App) {
    if let Some(state) = open_dialog_state(cx).filter(|state| state.borrow().running()) {
        state.borrow_mut().on_disconnected();
        window.refresh();
    }
}

/// The 16 px mark of a row.
fn mark(outcome: &ImportOutcome, cx: &App) -> AnyElement {
    let colors = cx.theme();
    match outcome {
        ImportOutcome::Running => Spinner::new()
            .with_size(px(16.))
            .color(colors.primary)
            .into_any_element(),
        ImportOutcome::Imported { .. } => Icon::new(IconName::CircleCheck)
            .with_size(px(16.))
            .text_color(colors.success)
            .into_any_element(),
        ImportOutcome::Refused(_) | ImportOutcome::LocationError => Icon::new(IconName::CircleX)
            .with_size(px(16.))
            .text_color(colors.danger)
            .into_any_element(),
    }
}

/// One row: the mark, the file name over the message.
fn row_element(position: usize, row: &Row, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;
    theme::row()
        .debug_selector(move || format!("import-row-{position}"))
        .w_full()
        .min_h(px(ROW_MIN_HEIGHT))
        .px_4()
        .py_2()
        .gap_3()
        .items_start()
        .border_b_1()
        .border_color(border)
        .child(div().flex_none().mt(px(2.)).child(mark(&row.outcome, cx)))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .text_start()
                .child(
                    div()
                        .text_sm()
                        .truncate()
                        .child(own_direction(&middle_ellipsis(&row.file))),
                )
                .when_some(message(&row.outcome), |column, text| {
                    column.child(div().text_xs().text_color(muted).whitespace_normal().child(text))
                }),
        )
        .into_any_element()
}

/// The Reason Descriptions: a header that opens and closes the list, and the list.
fn reasons_element(state: &Rc<RefCell<ImportDialog>>, cx: &App) -> Option<AnyElement> {
    let (codes, open) = {
        let state = state.borrow();
        (state.reasons(), state.reasons_open)
    };
    if codes.is_empty() {
        return None;
    }
    let muted = cx.theme().muted_foreground;
    let toggle = Rc::clone(state);
    let chevron = if open {
        theme::flip_icon(IconName::ChevronDown)
    } else {
        theme::flip_icon(IconName::ChevronRight)
    };
    let header = div().debug_selector(|| "import-reasons-toggle".to_string()).child(
        Button::new("import-reasons")
            .ghost()
            .w_full()
            .justify_start()
            .icon(chevron)
            .label(tr("Portal.ThemeImport.Type"))
            .on_click(move |_, window, _| {
                let mut state = toggle.borrow_mut();
                state.reasons_open = !state.reasons_open;
                window.refresh();
            }),
    );
    Some(
        v_flex()
            .gap_1()
            .child(header)
            .when(open, |column| {
                column.children(codes.into_iter().enumerate().map(|(position, code)| {
                    div()
                        .debug_selector(move || format!("import-reason-{position}"))
                        .px_4()
                        .text_xs()
                        .text_color(muted)
                        .whitespace_normal()
                        .text_start()
                        .child(reason_line(code))
                }))
            })
            .into_any_element(),
    )
}

/// The body of the dialog for the state it is in now.
fn content(state: &Rc<RefCell<ImportDialog>>, window: &Window, cx: &App) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let (summary, empty, rows) = {
        let state = state.borrow();
        (
            if state.nothing_imported() {
                tr("Portal.ThemeImport.Empty.Title")
            } else {
                state.summary()
            },
            state.nothing_imported(),
            state
                .rows()
                .iter()
                .enumerate()
                .map(|(position, row)| row_element(position, row, cx))
                .collect::<Vec<_>>(),
        )
    };
    let list = v_flex()
        .debug_selector(|| "import-list".to_string())
        .w_full()
        .max_h(px(LIST_MAX_HEIGHT))
        .children(rows)
        .overflow_y_scrollbar();
    body(
        window,
        [v_flex()
            .gap_3()
            .child(
                div()
                    .debug_selector(|| "import-summary".to_string())
                    .text_lg()
                    .font_semibold()
                    .text_start()
                    .child(summary),
            )
            .when(empty, |column| {
                column.child(
                    div()
                        .debug_selector(|| "import-empty-body".to_string())
                        .text_sm()
                        .text_color(muted)
                        .text_start()
                        .child(tr("Portal.ThemeImport.Empty.Body")),
                )
            })
            .child(list)
            .children(reasons_element(state, cx))
            .into_any_element()],
    )
}

/// Opens the dialog on `state`.
/// A drop on the dialog while it waits for the service joins it (LIB-07): the service queues the files behind the running import. The
/// dialog is modal, so the library page under it cannot take the drop.
fn show(state: &Rc<RefCell<ImportDialog>>, link: ServiceLink, window: &mut Window, cx: &mut App) {
    let state = Rc::clone(state);
    window.open_dialog(cx, move |dialog, window, cx| {
        let running = state.borrow().running();
        let close_state = Rc::clone(&state);
        dialog
            .title(tr("Portal.ThemeImport.Title"))
            .w(px(IMPORT_WIDTH))
            .keyboard(!running)
            .overlay_closable(!running)
            .close_button(!running)
            .child(
                div()
                    .on_drop({
                        let link = link.clone();
                        move |paths: &ExternalPaths, window, cx| {
                            if is_running(cx) {
                                open_import(paths.paths().to_vec(), link.clone(), window, cx);
                            }
                        }
                    })
                    .child(content(&state, window, cx)),
            )
            .footer(
                footer().child(
                    div().debug_selector(|| "import-close".to_string()).child(
                        Button::new("import-close")
                            .primary()
                            .label(tr("Portal.ThemeImport.Close"))
                            .disabled(running)
                            .on_click(move |_, window, cx| {
                                if !close_state.borrow().running() {
                                    cx.set_global(Open(None));
                                    window.close_dialog(cx);
                                }
                            }),
                    ),
                ),
            )
    });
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
    use sucrose_core::language::{Language, Source};
    use sucrose_ipc::portal::PortalRequest;

    use std::path::PathBuf;

    use sucrose_core::archive::CompatibilityType;
    use sucrose_ipc::{
        frame::{MAX_FRAME, encoded_len},
        portal::{ImportOutcome, MAX_IMPORT_FILES},
    };

    use super::{
        ImportDialog, NAME_CHARS, code_key, middle_ellipsis, on_disconnected, on_done, on_row, open_import,
        reason_line, split_requests,
    };
    use crate::{
        i18n::{self, test_log, tr},
        ipc::ServiceLink,
        theme,
    };

    fn imported(folder: &str) -> ImportOutcome {
        ImportOutcome::Imported {
            folder: folder.to_owned(),
            duplicate: false,
        }
    }

    fn paths(count: usize) -> Vec<PathBuf> {
        (0..count)
            .map(|index| PathBuf::from(format!("C:\\Themes\\theme-{index}.zip")))
            .collect()
    }

    /// The requests the Portal sent, as their path lists.
    fn sent(requests: &Receiver<PortalRequest>) -> Vec<Vec<String>> {
        requests
            .try_iter()
            .filter_map(|request| match request {
                PortalRequest::ImportThemes { paths } => Some(paths),
                _ => None,
            })
            .collect()
    }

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
        window.simulate_resize(size(px(900.), px(900.)));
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

    fn start(window: &mut VisualTestContext, link: &ServiceLink, count: usize) {
        let link = link.clone();
        window.update(|window, cx| open_import(paths(count), link, window, cx));
        draw(window);
    }

    fn row(window: &mut VisualTestContext, index: u32, file: &str, outcome: ImportOutcome) {
        let file = file.to_owned();
        window.update(|window, cx| on_row(index, file, outcome, window, cx));
        draw(window);
    }

    fn done(window: &mut VisualTestContext, imported: u32) -> bool {
        let reload = window.update(|window, cx| on_done(imported, window, cx));
        draw(window);
        reload
    }

    /// The text a key produced on the last drawn frame, from the log of the texts.
    fn drawn(log: &[(String, String)], key: &str) -> Option<String> {
        log.iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, text)| text.clone())
    }

    #[test]
    fn import_a_pick_is_split_by_count_and_in_the_order_picked() {
        let texts: Vec<String> = (0..150).map(|index| format!("C:\\Themes\\theme-{index}.zip")).collect();
        let requests = split_requests(texts.clone());

        assert_eq!(requests.iter().map(Vec::len).collect::<Vec<_>>(), [100, 50]);
        assert_eq!(requests.concat(), texts, "the order of the pick is kept");
        assert!(split_requests(Vec::new()).is_empty());
    }

    #[test]
    fn import_a_pick_of_long_paths_is_split_by_the_encoded_size_of_the_request() {
        let long = |index: usize| format!("C:\\{}\\theme-{index:03}.zip", "d".repeat(2000));
        let texts: Vec<String> = (0..100).map(long).collect();
        let requests = split_requests(texts.clone());

        assert!(
            requests.len() > 2,
            "100 paths of 2000 bytes do not fit one frame: {}",
            requests.len()
        );
        assert_eq!(requests.concat(), texts, "the order of the pick is kept");
        for request in requests {
            assert!(request.len() <= MAX_IMPORT_FILES);
            let length = encoded_len(&PortalRequest::ImportThemes { paths: request }).expect("it encodes");
            assert!(
                length <= MAX_FRAME as usize,
                "a request of {length} bytes is more than one frame"
            );
        }

        // 100 ordinary paths of about 600 bytes are one request, as the IPC test of 05-40 pins.
        let ordinary: Vec<String> = (0..100)
            .map(|index| format!("C:\\{}\\t{index:03}.zip", "d".repeat(580)))
            .collect();
        assert_eq!(split_requests(ordinary).len(), 1);
    }

    #[test]
    fn import_a_path_that_alone_does_not_fit_a_frame_is_left_out() {
        let huge = format!("C:\\{}.zip", "d".repeat(MAX_FRAME as usize));
        let requests = split_requests(vec!["C:\\a.zip".to_owned(), huge, "C:\\b.zip".to_owned()]);

        assert_eq!(requests, [vec!["C:\\a.zip".to_owned(), "C:\\b.zip".to_owned()]]);
    }

    #[test]
    fn import_two_requests_number_their_rows_one_after_the_other() {
        let mut dialog = ImportDialog::default();
        dialog.add_batch(2);
        dialog.add_batch(1);

        dialog.on_row(0, "a.zip".into(), imported("A"));
        dialog.on_row(1, "b.zip".into(), ImportOutcome::LocationError);
        assert!(dialog.on_done(1), "a request that imported a theme asks for a reload");
        assert!(dialog.running(), "the second request is still open");
        dialog.on_row(0, "c.zip".into(), ImportOutcome::Refused(CompatibilityType::Extension));
        assert!(!dialog.on_done(0));

        let files: Vec<&str> = dialog.rows().iter().map(|row| row.file.as_str()).collect();
        assert_eq!(files, ["a.zip", "b.zip", "c.zip"]);
        assert!(!dialog.running());
        assert_eq!(dialog.imported(), 1);
        // A report with no open request, or past its request, changes nothing.
        dialog.on_row(0, "late.zip".into(), imported("L"));
        assert_eq!(dialog.rows().len(), 3);
    }

    #[test]
    fn import_the_reasons_are_the_refused_codes_once_each_in_order() {
        let mut dialog = ImportDialog::default();
        dialog.add_batch(4);
        dialog.on_row(0, "a".into(), ImportOutcome::Refused(CompatibilityType::Extension));
        dialog.on_row(1, "b".into(), imported("B"));
        dialog.on_row(2, "c".into(), ImportOutcome::Refused(CompatibilityType::ZipType));
        dialog.on_row(3, "d".into(), ImportOutcome::Refused(CompatibilityType::Extension));

        assert_eq!(
            dialog.reasons(),
            [CompatibilityType::Extension, CompatibilityType::ZipType]
        );
    }

    #[test]
    fn import_a_long_file_name_is_cut_in_the_middle_and_keeps_its_end() {
        assert_eq!(middle_ellipsis("theme.zip"), "theme.zip");
        let cut = middle_ellipsis(&format!("{}-the-end.zip", "n".repeat(80)));
        assert_eq!(cut.chars().count(), NAME_CHARS);
        assert!(cut.contains('\u{2026}') && cut.ends_with("-the-end.zip"), "{cut}");
        assert!(cut.starts_with("nnnn"));
    }

    #[gpui_kit::test]
    fn import_dialog_shows_running_rows_then_results_in_order(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        start(window, &link, 3);
        assert!(dialog_open(window), "the dialog opened");
        assert_eq!(sent(&requests).concat().len(), 3, "the three paths went to the service");

        test_log::start();
        row(window, 0, "first.zip", ImportOutcome::Running);
        let log = test_log::take();
        assert!(has(window, "import-row-0"));
        assert!(
            !has(window, "import-row-1"),
            "a file the service has not reached has no row"
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeImport.SummaryRunning").as_deref(),
            Some("Importing 1 of 3…")
        );

        row(window, 0, "first.zip", imported("A"));
        row(window, 1, "second.zip", ImportOutcome::Running);
        row(
            window,
            1,
            "second.zip",
            ImportOutcome::Refused(CompatibilityType::Extension),
        );
        row(window, 2, "third.zip", ImportOutcome::Running);
        test_log::start();
        row(
            window,
            2,
            "third.zip",
            ImportOutcome::Imported {
                folder: "C".into(),
                duplicate: true,
            },
        );
        let log = test_log::take();
        assert_eq!(
            drawn(&log, "Portal.ThemeImport.SummaryRunning").as_deref(),
            Some("Importing 3 of 3…")
        );
        assert_eq!(
            drawn(&log, "Portal.ThemeImport.Duplicate").map(|text| text.starts_with("A theme with the same")),
            Some(true)
        );
        assert_eq!(
            drawn(&log, "Portal.Enum.CompatibilityType.Extension").as_deref(),
            Some("The related file is not '.zip' extension")
        );

        // The rows follow each other from the top, in the order picked.
        let tops: Vec<Pixels> = ["import-row-0", "import-row-1", "import-row-2"]
            .into_iter()
            .map(|name| bounds(window, name).top())
            .collect();
        assert!(tops[0] < tops[1] && tops[1] < tops[2], "{tops:?}");

        test_log::start();
        assert!(done(window, 2), "two themes came in");
        let log = test_log::take();
        assert_eq!(
            drawn(&log, "Portal.ThemeImport.Summary").as_deref(),
            Some("2 of 3 themes imported.")
        );
        assert!(
            !has(window, "import-empty-body"),
            "two themes came in, so the dialog is not empty"
        );
    }

    #[gpui_kit::test]
    fn import_close_and_escape_are_blocked_while_importing(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        start(window, &link, 1);
        row(window, 0, "a.zip", ImportOutcome::Running);

        window.simulate_keystrokes("escape");
        assert!(dialog_open(window), "Escape does not close the dialog while it imports");
        click(window, "import-close");
        assert!(dialog_open(window), "a disabled Close does nothing");

        row(window, 0, "a.zip", imported("A"));
        done(window, 1);
        window.simulate_keystrokes("escape");
        assert!(!dialog_open(window), "Escape closes the dialog when the import ended");

        // Close ends it too.
        start(window, &link, 1);
        row(window, 0, "a.zip", imported("A"));
        done(window, 1);
        click(window, "import-close");
        assert!(!dialog_open(window), "Close closed the dialog");
    }

    #[gpui_kit::test]
    fn import_with_nothing_imported_shows_the_empty_state(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        start(window, &link, 1);
        row(
            window,
            0,
            "notes.txt",
            ImportOutcome::Refused(CompatibilityType::Extension),
        );
        assert!(!has(window, "import-empty-body"), "not before the run ended");

        test_log::start();
        done(window, 0);
        let log = test_log::take();
        assert_eq!(
            drawn(&log, "Portal.ThemeImport.Empty.Title").as_deref(),
            Some("No themes were imported.")
        );
        assert!(has(window, "import-empty-body"), "the Import empty body is shown");
        assert!(has(window, "import-row-0"), "the row with its reason stays");
    }

    #[gpui_kit::test]
    fn import_reason_descriptions_list_only_the_codes_that_occurred(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        start(window, &link, 4);
        row(window, 0, "a.zip", ImportOutcome::Refused(CompatibilityType::Extension));
        row(window, 1, "b.zip", imported("B"));
        row(window, 2, "c.zip", ImportOutcome::Refused(CompatibilityType::ZipType));
        row(window, 3, "d.zip", ImportOutcome::Refused(CompatibilityType::Extension));
        done(window, 1);

        assert!(has(window, "import-reasons-toggle"), "the section is there");
        assert!(!has(window, "import-reason-0"), "it is collapsed");
        click(window, "import-reasons-toggle");
        assert!(has(window, "import-reason-0") && has(window, "import-reason-1"));
        assert!(
            !has(window, "import-reason-2"),
            "two codes occurred, three rows are not drawn"
        );
        assert_eq!(
            [
                reason_line(CompatibilityType::Extension),
                reason_line(CompatibilityType::ZipType)
            ],
            [
                "Extension: The related file is not '.zip' extension",
                "ZipType: The related file is not a real '.zip' file"
            ]
        );
        click(window, "import-reasons-toggle");
        assert!(!has(window, "import-reason-0"), "a second click collapses it again");
    }

    #[gpui_kit::test]
    fn import_a_second_pick_while_one_runs_joins_the_open_dialog(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        start(window, &link, 2);
        row(window, 0, "a.zip", ImportOutcome::Running);
        start(window, &link, 1);
        assert_eq!(
            sent(&requests).iter().map(Vec::len).collect::<Vec<_>>(),
            [2, 1],
            "both picks went to the service"
        );

        // The service answers the first request, then the second: the rows follow each other in one list.
        row(window, 0, "a.zip", imported("A"));
        row(window, 1, "b.zip", imported("B"));
        done(window, 2);
        row(
            window,
            0,
            "c.zip",
            ImportOutcome::Refused(CompatibilityType::InvalidFile),
        );
        assert!(has(window, "import-row-2"), "the second pick's file is the third row");
        test_log::start();
        done(window, 0);
        let log = test_log::take();
        assert_eq!(
            drawn(&log, "Portal.ThemeImport.Summary").as_deref(),
            Some("2 of 3 themes imported.")
        );
    }

    /// WR-17: with the link down an import opens no dialog and sends nothing (it would wait for answers that never come).
    #[gpui_kit::test]
    fn import_with_the_link_down_opens_no_waiting_dialog(cx: &mut TestAppContext) {
        let (window, link, requests) = window("EN", cx);
        window.update(|_, cx| crate::dialogs::set_link_up(false, cx));
        start(window, &link, 2);
        assert!(!dialog_open(window), "no dialog");
        assert!(!window.update(|_, cx| super::is_running(cx)));
        assert!(requests.try_iter().next().is_none(), "nothing was sent");

        window.update(|_, cx| crate::dialogs::set_link_up(true, cx));
        start(window, &link, 1);
        assert!(window.update(|_, cx| super::is_running(cx)));
        assert!(requests.try_iter().next().is_some());
    }

    #[gpui_kit::test]
    fn import_losing_the_service_ends_the_wait(cx: &mut TestAppContext) {
        let (window, link, _requests) = window("EN", cx);
        start(window, &link, 2);
        row(window, 0, "a.zip", ImportOutcome::Running);

        window.update(on_disconnected);
        draw(window);
        window.simulate_keystrokes("escape");
        assert!(!dialog_open(window), "the dialog can be closed again");
    }

    #[gpui_kit::test]
    fn rtl_import_dialog_draws_code_names_left_to_right(cx: &mut TestAppContext) {
        for (code, rtl) in [("EN", false), ("AR", true), ("HE", true)] {
            let (window, link, _requests) = window(code, cx);
            start(window, &link, 1);
            row(
                window,
                0,
                "notes.txt",
                ImportOutcome::Refused(CompatibilityType::Extension),
            );
            done(window, 0);
            click(window, "import-reasons-toggle");
            assert!(has(window, "import-reason-0"), "{code}: the line is drawn");

            let line = reason_line(CompatibilityType::Extension);
            let run = "\u{202A}Extension\u{202C}";
            assert_eq!(
                line.contains(run),
                rtl,
                "{code}: the code name is its own left-to-right run only in {rtl} layouts: {line:?}"
            );
            assert_eq!(
                line.starts_with('\u{202B}'),
                rtl,
                "{code}: the line is one right-to-left run"
            );
        }
    }

    #[test]
    fn import_every_code_has_a_text_and_two_are_reworded() {
        for code in CompatibilityType::ALL {
            let key = code_key(code);
            let text = tr(&key);
            assert_ne!(text.as_ref(), key, "{key} has no English text");
            assert!(!text.trim().is_empty(), "{key} is empty");
        }
        assert_eq!(
            tr(&code_key(CompatibilityType::Access)).as_ref(),
            "You don't have permission to access the relevant file"
        );
        assert_eq!(
            tr(&code_key(CompatibilityType::UnforeseenConsequences)).as_ref(),
            "Something unexpected happened while checking this file."
        );
    }
}
