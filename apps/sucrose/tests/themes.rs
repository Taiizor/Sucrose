//! Theme operations through a running service (Round C, THEM-01, THEM-03, THEM-04, D-27): the delete of a theme from the library,
//! the import of `.zip` themes and the creation of Url, YouTube, Gif and Video themes. Two ignored drivers (`themes_measure_*`)
//! feed the measurements of 05-54.
//!
//! Every test starts the real `sucrose` binary on a scratch data folder under the target directory and ends it when the test ends
//! (the service is killed when its handle drops). The recycle bin is not faked in a running service, so only the one ignored
//! live test moves anything into the real bin: a scratch theme folder it created itself, whose name says it is a Sucrose test.
//! Run it once with `cargo test -p sucrose --test themes themes_delete_live -- --ignored`.

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use common::{
    Need, PortalClient, TestService, needs, service_log, service_runs, tone_video_file, use_theme,
    wait_for_engine_starts_on_every_slot, wait_for_service_log, write_gif_theme,
};
use serde_json::json;
use sucrose_core::archive::{CompatibilityType, compress_theme, validate_archive};
use sucrose_core::{
    author::FieldError,
    theme::{WallpaperType, check_selected, read_info},
    version::app_version,
};
use sucrose_ipc::portal::{
    CreateFailure, CreateStageView, CreateThemeView, DeleteOutcome, ExportOutcome, ImportOutcome, PortalEvent,
    PortalRequest, SaveOutcome, ThemeEditView, UseOutcome,
};

/// How long the service gets to answer a delete.
const ANSWER_WAIT: Duration = Duration::from_secs(60);

/// A service on a scratch data folder with telemetry off and the built-in GIF renderer for GIF themes. Auto Start for created
/// themes is off: a created Url or YouTube theme must never load an address in a window of this machine.
fn service(name: &str) -> TestService {
    TestService::start(
        name,
        &json!({ "General": { "TelemetryData": false }, "Engine": { "Gif": "XavierLive", "LibraryStart": false } }),
    )
}

/// A valid request for a theme of `kind` with the address `source`, with the defaults for cover and preview.
fn create_view(kind: WallpaperType, source: &str) -> CreateThemeView {
    CreateThemeView {
        kind,
        source: source.to_owned(),
        thumbnail: None,
        preview: None,
        title: "A theme made by a test".to_owned(),
        description: "Created through the service.".to_owned(),
        author: "Sucrose".to_owned(),
        contact: "someone@example.com".to_owned(),
        tags: vec!["fixture".to_owned(), "test".to_owned()],
        arguments: None,
    }
}

/// Sends a create and returns the stages up to the one that ends it, skipping the other events.
fn create(portal: &mut PortalClient, view: CreateThemeView) -> Vec<CreateStageView> {
    portal.request(&PortalRequest::CreateTheme(view));
    let mut seen = Vec::new();
    let deadline = Instant::now() + ANSWER_WAIT;
    while Instant::now() < deadline {
        if let Some(PortalEvent::CreateProgress(stage)) = portal.next_event_any() {
            let last = matches!(
                stage,
                CreateStageView::Done { .. } | CreateStageView::Started { .. } | CreateStageView::Failed(_)
            );
            seen.push(stage);
            if last {
                return seen;
            }
        }
    }
    panic!("no end of the create within {ANSWER_WAIT:?}: {seen:?}");
}

/// Sends a delete of `folder` and returns how it ended, skipping the other events.
fn delete(portal: &mut PortalClient, folder: &str) -> DeleteOutcome {
    portal.request(&PortalRequest::DeleteTheme {
        folder: folder.to_owned(),
    });
    let deadline = Instant::now() + ANSWER_WAIT;
    while Instant::now() < deadline {
        if let Some(PortalEvent::ThemeDeleted {
            folder: answered,
            outcome,
        }) = portal.next_event_any()
        {
            assert_eq!(answered, folder, "the answer names the folder it is for");
            return outcome;
        }
    }
    panic!("no ThemeDeleted for {folder:?} within {ANSWER_WAIT:?}");
}

/// Sends a save of `folder` and returns how it ended, skipping the other events.
fn save(portal: &mut PortalClient, folder: &str, edit: ThemeEditView) -> SaveOutcome {
    portal.request(&PortalRequest::SaveTheme {
        folder: folder.to_owned(),
        edit,
    });
    let deadline = Instant::now() + ANSWER_WAIT;
    while Instant::now() < deadline {
        if let Some(PortalEvent::ThemeSaved {
            folder: answered,
            outcome,
        }) = portal.next_event_any()
        {
            assert_eq!(answered, folder, "the answer names the folder it is for");
            return outcome;
        }
    }
    panic!("no ThemeSaved for {folder:?} within {ANSWER_WAIT:?}");
}

/// Sends an export of `folder` to `destination` and returns how it ended, skipping the other events.
fn export(portal: &mut PortalClient, folder: &str, destination: &str) -> ExportOutcome {
    portal.request(&PortalRequest::ExportTheme {
        folder: folder.to_owned(),
        destination: destination.to_owned(),
    });
    let deadline = Instant::now() + ANSWER_WAIT;
    while Instant::now() < deadline {
        if let Some(PortalEvent::ExportResult {
            folder: answered,
            outcome,
        }) = portal.next_event_any()
        {
            assert_eq!(answered, folder, "the answer names the folder it is for");
            return outcome;
        }
    }
    panic!("no ExportResult for {folder:?} within {ANSWER_WAIT:?}");
}

/// The files of `dir` with their sizes, by name, sorted.
fn file_sizes(dir: &Path) -> Vec<(String, u64)> {
    let mut found: Vec<(String, u64)> = fs::read_dir(dir)
        .expect("the folder reads")
        .map(|entry| {
            let entry = entry.expect("an entry");
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.metadata().expect("metadata").len(),
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn themes_export_then_import_round_trips_through_the_service() {
    const NAME: &str = "themes_export_then_import_round_trips_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-export");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let stages = create(&mut portal, create_view(WallpaperType::Url, "http://127.0.0.1/page"));
    let Some(CreateStageView::Done { folder }) = stages.last() else {
        panic!("the theme is created first: {stages:?}");
    };
    let theme = service.dir.join("Library").join(folder);

    // The export writes the archive the legacy check accepts, and nothing else.
    let out = service.dir.join("Exports");
    fs::create_dir_all(&out).expect("the export folder");
    let archive = out.join("Created.zip");
    let destination = archive.to_string_lossy().into_owned();
    assert_eq!(
        export(&mut portal, folder, &destination),
        ExportOutcome::Exported {
            path: destination.clone()
        }
    );
    assert_eq!(
        validate_archive(&archive, &app_version(), &|_| false),
        CompatibilityType::Pass
    );
    assert_eq!(fs::read_dir(&out).expect("reads").count(), 1, "no .part file is left");
    wait_for_service_log(&service, &format!("theme exported folder={folder}"), 10);

    // A relative path, a folder that is not a theme and a premium theme write nothing.
    assert_eq!(export(&mut portal, folder, "relative.zip"), ExportOutcome::Failed);
    assert_eq!(export(&mut portal, "NoSuchTheme", &destination), ExportOutcome::Failed);
    assert_eq!(export(&mut portal, "..", &destination), ExportOutcome::Failed);
    fs::write(theme.join("SucrosePremium.json"), b"{}").expect("the premium mark");
    let premium = out.join("Premium.zip");
    assert_eq!(
        export(&mut portal, folder, &premium.to_string_lossy()),
        ExportOutcome::Premium
    );
    assert!(!premium.exists());
    fs::remove_file(theme.join("SucrosePremium.json")).expect("the mark goes");

    // A second service imports the archive: the same file names and sizes come back.
    let second = TestService::start(
        "themes-export-second",
        &json!({ "General": { "TelemetryData": false }, "Engine": { "LibraryStart": false } }),
    );
    let (mut other, _) = PortalClient::hello(&second, None);
    let events = import(&mut other, &[destination]);
    let [
        _,
        PortalEvent::ImportRow {
            outcome: ImportOutcome::Imported { folder: imported, .. },
            ..
        },
        PortalEvent::ImportDone { imported: 1, total: 1 },
    ] = events.as_slice()
    else {
        panic!("the archive imports: {events:?}");
    };
    assert_eq!(
        file_sizes(&second.dir.join("Library").join(imported)),
        file_sizes(&theme)
    );
}

#[test]
fn themes_save_a_turkish_title_through_the_service() {
    const NAME: &str = "themes_save_a_turkish_title_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-save-turkish");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let stages = create(&mut portal, create_view(WallpaperType::Url, "http://127.0.0.1/page"));
    let Some(CreateStageView::Done { folder }) = stages.last() else {
        panic!("the theme is created first: {stages:?}");
    };
    let theme = service.dir.join("Library").join(folder);
    let before = read_info(&theme).expect("the created theme parses");

    let mut edit = ThemeEditView {
        title: before.title.clone(),
        description: before.description.clone(),
        author: "Sucrose".to_owned(),
        contact: before.contact.clone(),
        tags: before.tags.clone(),
        arguments: None,
        localization: Some(std::collections::BTreeMap::from([(
            "TR".to_owned(),
            sucrose_core::theme::LocalizedText {
                title: "Bir tema".to_owned(),
                description: "Servis ile kaydedildi.".to_owned(),
            },
        )])),
    };
    let outcome = save(&mut portal, folder, edit.clone());
    let SaveOutcome::Saved { version } = outcome else {
        panic!("the save is accepted: {outcome:?}");
    };
    let after = read_info(&theme).expect("the saved theme parses");
    let turkish = after
        .localization
        .as_ref()
        .and_then(|map| map.get("TR"))
        .expect("a Turkish entry");
    assert_eq!(turkish.title, "Bir tema");
    assert_eq!(after.version.to_string(), version);
    assert_ne!(after.version, before.version, "the version was raised");
    assert_eq!(after.app_version, before.app_version, "AppVersion is not touched");
    assert_eq!(
        (after.kind, after.source.as_str()),
        (before.kind, before.source.as_str())
    );
    wait_for_service_log(&service, &format!("theme saved folder={folder} version={version}"), 10);

    // A refused field answers Invalid and writes nothing; a folder that is not there answers Missing.
    edit.title.clear();
    assert_eq!(
        save(&mut portal, folder, edit.clone()),
        SaveOutcome::Invalid(FieldError::Title)
    );
    assert_eq!(read_info(&theme).expect("still parses").version, after.version);
    assert_eq!(save(&mut portal, "NoSuchTheme", edit), SaveOutcome::Missing);
    assert_eq!(
        save(
            &mut portal,
            "..",
            ThemeEditView {
                title: "t".to_owned(),
                description: "d".to_owned(),
                author: "a".to_owned(),
                contact: "someone@example.com".to_owned(),
                tags: None,
                arguments: None,
                localization: None,
            }
        ),
        SaveOutcome::Missing
    );
}

/// Makes a valid Gif theme folder `<service>/Source/<name>` (every file its info names) and packs it as `<service>/Archives/<name>.zip`
/// with the exporter; returns the archive's absolute path.
fn make_archive(service: &TestService, name: &str) -> String {
    let source = service.dir.join("Source").join(name);
    fs::create_dir_all(&source).expect("the source folder can be created");
    let info = json!({
        "AppVersion": "1.0.0.0",
        "Version": "1.0.0.0",
        "Title": format!("Import fixture {name}"),
        "Thumbnail": "thumbnail.png",
        "Preview": "preview.gif",
        "Description": "A theme made to be imported by a test.",
        "Author": "Sucrose",
        "License": null,
        "Contact": "https://example.com/import",
        "Type": 0,
        "Source": "animation.gif",
        "Tags": ["fixture"],
        "Arguments": null,
    });
    fs::write(
        source.join("SucroseInfo.json"),
        serde_json::to_vec_pretty(&info).expect("the theme info encodes"),
    )
    .expect("the theme info can be written");
    for file in ["thumbnail.png", "preview.gif", "animation.gif"] {
        fs::write(source.join(file), file.as_bytes()).expect("a theme file can be written");
    }
    let archives = service.dir.join("Archives");
    fs::create_dir_all(&archives).expect("the archive folder can be created");
    let archive = archives.join(format!("{name}.zip"));
    compress_theme(&source, &archive).expect("the theme is compressed");
    archive.to_string_lossy().into_owned()
}

/// Sends an import of `paths` and returns the rows and the summary it ends with, skipping the other events.
fn import(portal: &mut PortalClient, paths: &[String]) -> Vec<PortalEvent> {
    import_within(portal, paths, ANSWER_WAIT)
}

/// [`import`] with its own time to wait for the end.
fn import_within(portal: &mut PortalClient, paths: &[String], wait: Duration) -> Vec<PortalEvent> {
    portal.request(&PortalRequest::ImportThemes { paths: paths.to_vec() });
    let mut seen = Vec::new();
    let deadline = Instant::now() + wait;
    while Instant::now() < deadline {
        match portal.next_event_any() {
            Some(event @ PortalEvent::ImportDone { .. }) => {
                seen.push(event);
                return seen;
            }
            Some(event @ PortalEvent::ImportRow { .. }) => seen.push(event),
            _ => {}
        }
    }
    panic!("no ImportDone within {wait:?}: {seen:?}");
}

#[test]
fn themes_create_a_url_theme_through_the_service() {
    const NAME: &str = "themes_create_a_url_theme_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-create-url");
    let (mut portal, _) = PortalClient::hello(&service, None);

    let stages = create(&mut portal, create_view(WallpaperType::Url, "http://127.0.0.1/page"));

    let [
        CreateStageView::Copying,
        CreateStageView::Preview,
        CreateStageView::Cover,
        CreateStageView::Writing,
        CreateStageView::Done { folder },
    ] = stages.as_slice()
    else {
        panic!("the four stages in order, then Done (Auto Start is off): {stages:?}");
    };
    let library = service.dir.join("Library");
    let theme = library.join(folder);
    let info = read_info(&theme).expect("the created theme parses");
    assert_eq!(info.kind, WallpaperType::Url);
    assert_eq!(info.source, "http://127.0.0.1/page");
    assert_eq!(info.title, "A theme made by a test");
    assert_eq!(info.app_version, app_version());
    assert_eq!(info.tags, Some(vec!["fixture".to_owned(), "test".to_owned()]));
    assert!(theme.join(&info.thumbnail).is_file() && theme.join(&info.preview).is_file());
    let names: Vec<_> = fs::read_dir(&library)
        .expect("the library reads")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names.as_slice(),
        std::slice::from_ref(folder),
        "the library holds the finished folder only, no .tmp"
    );
    let log = wait_for_service_log(&service, &format!("theme created folder={folder} kind=Url"), 10);
    assert!(log.contains("theme worker started"), "{log}");
}

#[test]
fn themes_create_a_gif_theme_through_the_service() {
    use image::{
        Delay, Frame, Rgba, RgbaImage,
        codecs::gif::{GifEncoder, Repeat},
    };

    const NAME: &str = "themes_create_a_gif_theme_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-create-gif");
    let (mut portal, _) = PortalClient::hello(&service, None);
    // A GIF wider than the preview limit, in the service's own scratch folder (never a file of the maintainer's library).
    let source = service.dir.join("Source Picture.gif");
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut bytes, 10);
        encoder.set_repeat(Repeat::Infinite).expect("repeat");
        for index in 0..4_u8 {
            let image = RgbaImage::from_pixel(640, 360, Rgba([index * 50, 80, 180, 255]));
            encoder
                .encode_frame(Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(100, 1)))
                .expect("frame");
        }
    }
    fs::write(&source, &bytes).expect("the gif source");

    let stages = create(&mut portal, create_view(WallpaperType::Gif, &source.to_string_lossy()));

    let [
        CreateStageView::Copying,
        CreateStageView::Preview,
        CreateStageView::Cover,
        CreateStageView::Writing,
        CreateStageView::Done { folder },
    ] = stages.as_slice()
    else {
        panic!("the four stages in order, then Done: {stages:?}");
    };
    let theme = service.dir.join("Library").join(folder);
    let info = read_info(&theme).expect("the created theme parses");
    assert_eq!(info.kind, WallpaperType::Gif);
    assert_eq!(info.source, "s_Source Picture.gif");
    assert_eq!(fs::read(theme.join(&info.source)).expect("the copy"), bytes);
    assert_eq!(info.thumbnail, "Thumbnail.jpg");
    assert_eq!(info.preview, "Preview.gif");
    let cover = fs::read(theme.join("Thumbnail.jpg")).expect("the cover");
    assert_eq!(
        &cover[..3],
        &[0xFF, 0xD8, 0xFF],
        "a JPEG, from the shell or the default"
    );
    let preview = fs::read(theme.join("Preview.gif")).expect("the preview");
    assert_eq!(&preview[..3], b"GIF");
    assert!(
        preview.len() < bytes.len() * 2,
        "a copy of the GIF, not an unrelated file"
    );
    let log = wait_for_service_log(&service, &format!("theme created folder={folder} kind=Gif"), 10);
    assert!(log.contains("theme preview kind=gif"), "{log}");
    assert!(log.contains("theme cover source="), "{log}");
}

/// The tone video of `cargo xtask synth-library --media-fixtures`: `SUCROSE_TEST_VIDEO`, else the folder under `target/` the verify of
/// 05-45 makes, and on macOS the one [`tone_video_file`] finds (CI makes it there). Panics when there is none, so a missing
/// fixture is a failure and not a skipped proof.
fn tone_video() -> PathBuf {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_VIDEO") {
        return PathBuf::from(path);
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/preview-fixtures/Library/tone-video/tone.avi");
    if cfg!(target_os = "macos")
        && let Some(path) = tone_video_file()
    {
        return path;
    }
    assert!(
        path.is_file(),
        "the tone fixture is missing: run `cargo xtask synth-library --out target/preview-fixtures --count 2 --media-fixtures --force` or set SUCROSE_TEST_VIDEO"
    );
    path
}

#[test]
fn themes_create_a_video_theme_through_the_service() {
    const NAME: &str = "themes_create_a_video_theme_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let tone = tone_video();
    let service = service("themes-create-video");
    let (mut portal, _) = PortalClient::hello(&service, None);
    // The fixture copied into the service's own scratch folder: the theme is made from that copy.
    let source = service.dir.join("Tone Clip.avi");
    fs::copy(&tone, &source).expect("the video source");

    let stages = create(
        &mut portal,
        create_view(WallpaperType::Video, &source.to_string_lossy()),
    );

    let [
        CreateStageView::Copying,
        CreateStageView::Preview,
        CreateStageView::Cover,
        CreateStageView::Writing,
        CreateStageView::Done { folder },
    ] = stages.as_slice()
    else {
        panic!("the four stages in order, then Done: {stages:?}");
    };
    let theme = service.dir.join("Library").join(folder);
    let info = read_info(&theme).expect("the created theme parses");
    assert_eq!(info.kind, WallpaperType::Video);
    assert_eq!(info.source, "s_Tone Clip.avi");
    assert_eq!(
        fs::read(theme.join(&info.source)).expect("the copy"),
        fs::read(&source).expect("the source")
    );
    let cover = fs::read(theme.join("Thumbnail.jpg")).expect("the cover");
    assert_eq!(
        &cover[..3],
        &[0xFF, 0xD8, 0xFF],
        "a JPEG, from the shell or the default"
    );
    let preview = fs::read(theme.join("Preview.gif")).expect("the preview");
    assert_eq!(&preview[..3], b"GIF");
    let default =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/theme/Preview.gif")).expect("the default");
    if cfg!(windows) {
        assert_ne!(preview, default, "the preview is made from the video, not the default");
        assert!(preview.len() as u64 <= 1_572_864, "{} bytes", preview.len());
    }
    let log = wait_for_service_log(&service, &format!("theme created folder={folder} kind=Video"), 10);
    if cfg!(windows) {
        assert!(log.contains("theme preview kind=video"), "{log}");
        assert!(!log.contains("theme preview is the default"), "{log}");
    }
}

#[test]
fn themes_create_a_web_theme_through_the_service() {
    const NAME: &str = "themes_create_a_web_theme_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-create-web");
    let (mut portal, _) = PortalClient::hello(&service, None);
    // A small site in the service's own scratch folder: the folder of the picked page is copied whole.
    let site = service.dir.join("Hello Site");
    fs::create_dir_all(site.join("assets")).expect("the site folder");
    fs::write(site.join("hello.html"), b"<html><body>hello</body></html>").expect("the page");
    fs::write(site.join("assets").join("hello.js"), b"let hello = 1;").expect("the script");

    let stages = create(
        &mut portal,
        create_view(WallpaperType::Web, &site.join("hello.html").to_string_lossy()),
    );

    let [
        CreateStageView::Copying,
        CreateStageView::Preview,
        CreateStageView::Cover,
        CreateStageView::Writing,
        CreateStageView::Done { folder },
    ] = stages.as_slice()
    else {
        panic!("the four stages in order, then Done: {stages:?}");
    };
    let theme = service.dir.join("Library").join(folder);
    let info = read_info(&theme).expect("the created theme parses");
    assert_eq!(info.kind, WallpaperType::Web);
    assert_eq!(info.source, "hello.html", "the source is the picked file's name");
    assert_eq!(
        fs::read(theme.join("hello.html")).expect("the page"),
        b"<html><body>hello</body></html>"
    );
    assert_eq!(
        fs::read(theme.join("assets").join("hello.js")).expect("the script"),
        b"let hello = 1;"
    );
    assert_eq!(
        &fs::read(theme.join("Thumbnail.jpg")).expect("the cover")[..3],
        &[0xFF, 0xD8, 0xFF]
    );
    assert_eq!(&fs::read(theme.join("Preview.gif")).expect("the preview")[..3], b"GIF");
    // The Use gate of Phase 4 accepts the theme as a Web theme.
    let selected = check_selected(
        &service.dir.join("Library"),
        folder,
        &app_version(),
        &[WallpaperType::Web],
    );
    assert!(selected.is_ok(), "{selected:?}");
    let log = wait_for_service_log(&service, &format!("theme created folder={folder} kind=Web"), 10);
    assert!(log.contains("theme create guard: the folder is ready"), "{log}");
}

#[test]
fn themes_create_an_application_theme_through_the_service() {
    const NAME: &str = "themes_create_an_application_theme_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-create-application");
    let (mut portal, _) = PortalClient::hello(&service, None);
    // A placeholder program in a folder of the service's own scratch folder: it is copied and never started (Auto Start is off).
    let tool = service.dir.join("Tool Folder");
    fs::create_dir_all(&tool).expect("the program folder");
    fs::write(tool.join("tool.exe"), b"MZ placeholder").expect("the placeholder");
    fs::write(tool.join("tool.ini"), b"[tool]").expect("a data file");

    let mut view = create_view(WallpaperType::Application, &tool.join("tool.exe").to_string_lossy());
    view.arguments = Some("--window --quiet".to_owned());
    let stages = create(&mut portal, view);

    let Some(CreateStageView::Done { folder }) = stages.last() else {
        panic!("the create ends Done (Auto Start is off, nothing is started): {stages:?}");
    };
    assert_eq!(stages.len(), 5, "four stages, then Done: {stages:?}");
    let theme = service.dir.join("Library").join(folder);
    let info = read_info(&theme).expect("the created theme parses");
    assert_eq!(info.kind, WallpaperType::Application);
    assert_eq!(info.source, "tool.exe");
    assert_eq!(info.arguments.as_deref(), Some("--window --quiet"));
    assert_eq!(
        fs::read(theme.join("tool.exe")).expect("the program"),
        b"MZ placeholder"
    );
    assert_eq!(fs::read(theme.join("tool.ini")).expect("the data file"), b"[tool]");

    // Empty arguments are stored as none.
    let stages = create(
        &mut portal,
        create_view(WallpaperType::Application, &tool.join("tool.exe").to_string_lossy()),
    );
    let Some(CreateStageView::Done { folder }) = stages.last() else {
        panic!("the second create ends Done: {stages:?}");
    };
    let info = read_info(&service.dir.join("Library").join(folder)).expect("the created theme parses");
    assert_eq!(info.arguments, None);
    let log = wait_for_service_log(&service, &format!("theme created folder={folder} kind=Application"), 10);
    assert!(log.contains("theme create guard: the folder is ready"), "{log}");
}

#[test]
fn themes_create_a_youtube_theme_through_the_service() {
    const NAME: &str = "themes_create_a_youtube_theme_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-create-youtube");
    let (mut portal, _) = PortalClient::hello(&service, None);
    let library = service.dir.join("Library");

    for address in [
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://www.youtube.com/playlist?list=PL0123456789abcdef",
    ] {
        let stages = create(&mut portal, create_view(WallpaperType::YouTube, address));
        let Some(CreateStageView::Done { folder }) = stages.last() else {
            panic!("the create ends Done (Auto Start is off): {stages:?}");
        };
        assert_eq!(stages.len(), 5, "four stages, then Done: {stages:?}");
        let info = read_info(&library.join(folder)).expect("the created theme parses");
        assert_eq!(info.kind, WallpaperType::YouTube);
        assert_eq!(info.source, address);
        // The Use gate of Phase 4 accepts the theme as a YouTube theme.
        let selected = check_selected(&library, folder, &app_version(), &[WallpaperType::YouTube]);
        assert!(selected.is_ok(), "{address}: {selected:?}");
    }
}

#[test]
fn themes_create_refuses_a_bad_youtube_address() {
    const NAME: &str = "themes_create_refuses_a_bad_youtube_address";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-create-bad");
    let (mut portal, _) = PortalClient::hello(&service, None);

    let stages = create(
        &mut portal,
        create_view(WallpaperType::YouTube, "https://example.com/watch?v=abc"),
    );
    assert_eq!(
        stages,
        [CreateStageView::Failed(CreateFailure::Invalid(FieldError::YouTube))]
    );
    // The service checks the fields itself: a title over the limit is refused although this request came from a test.
    let mut long = create_view(WallpaperType::Url, "http://127.0.0.1/page");
    long.title = "t".repeat(51);
    assert_eq!(
        create(&mut portal, long),
        [CreateStageView::Failed(CreateFailure::Invalid(FieldError::Title))]
    );

    let library = service.dir.join("Library");
    let left = fs::read_dir(&library).map_or(0, Iterator::count);
    assert_eq!(left, 0, "a refused create leaves nothing in the library");
    let log = wait_for_service_log(&service, "theme create failed reason=Invalid(YouTube)", 10);
    assert!(!log.contains("theme created"), "{log}");
}

#[test]
fn themes_import_one_archive_through_the_service() {
    const NAME: &str = "themes_import_one_archive_through_the_service";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-import-one");
    let archive = make_archive(&service, "one");
    let (mut portal, _) = PortalClient::hello(&service, None);

    let events = import(&mut portal, &[archive]);

    let [
        PortalEvent::ImportRow {
            index: 0,
            total: 1,
            file,
            outcome: ImportOutcome::Running,
        },
        PortalEvent::ImportRow {
            outcome: ImportOutcome::Imported {
                folder,
                duplicate: false,
            },
            ..
        },
        PortalEvent::ImportDone { imported: 1, total: 1 },
    ] = events.as_slice()
    else {
        panic!("a Running row, an Imported row and the summary: {events:?}");
    };
    assert_eq!(file, "one.zip");
    let theme = service.dir.join("Library").join(folder);
    for name in ["SucroseInfo.json", "thumbnail.png", "preview.gif", "animation.gif"] {
        assert!(theme.join(name).is_file(), "{name} is in the imported folder");
    }
    let names: Vec<_> = fs::read_dir(service.dir.join("Library"))
        .expect("the library reads")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names.as_slice(),
        std::slice::from_ref(folder),
        "the library holds the finished folder only, no .tmp"
    );
    let log = wait_for_service_log(&service, &format!("theme imported folder={folder}"), 10);
    assert!(log.contains("theme worker started"), "{log}");
}

#[test]
fn themes_import_of_a_text_file_is_refused_with_its_code() {
    const NAME: &str = "themes_import_of_a_text_file_is_refused_with_its_code";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-import-text");
    let text = service.dir.join("not-a-theme.zip");
    fs::write(&text, "this is not an archive").expect("a text file can be written");
    let (mut portal, _) = PortalClient::hello(&service, None);

    let events = import(&mut portal, &[text.to_string_lossy().into_owned()]);

    assert!(
        matches!(
            events.as_slice(),
            [
                PortalEvent::ImportRow {
                    outcome: ImportOutcome::Running,
                    ..
                },
                PortalEvent::ImportRow {
                    outcome: ImportOutcome::Refused(CompatibilityType::ZipType),
                    ..
                },
                PortalEvent::ImportDone { imported: 0, total: 1 },
            ]
        ),
        "{events:?}"
    );
    let library = service.dir.join("Library");
    let left = fs::read_dir(&library).map_or(0, Iterator::count);
    assert_eq!(left, 0, "a refused archive leaves nothing in the library");
    let log = wait_for_service_log(&service, "theme import file=not-a-theme.zip code=ZipType", 10);
    assert!(!log.contains("theme imported"), "{log}");
}

#[test]
fn themes_delete_of_a_missing_folder_answers_missing() {
    const NAME: &str = "themes_delete_of_a_missing_folder_answers_missing";
    if !service_runs(NAME) {
        return;
    }
    let service = service("themes-delete-missing");
    fs::create_dir_all(service.dir.join("Library").join("Staged.tmp")).expect("a staging folder can be created");
    write_gif_theme(&service, "kept");
    let (mut portal, _) = PortalClient::hello(&service, None);

    // A name the library does not hold: the theme worker looks and answers Missing.
    assert_eq!(
        delete(&mut portal, "NoSuchThemeFolder0123456789"),
        DeleteOutcome::Missing
    );
    let log = wait_for_service_log(&service, "theme delete refused folder=NoSuchThemeFolder0123456789", 10);
    assert!(
        log.contains("theme worker started"),
        "the first job started the worker: {log}"
    );
    // A name that is no library folder is refused by the service itself, and nothing is queued for it.
    for name in ["..", "../Library", "Staged.tmp", "a/b", "C:kept"] {
        assert_eq!(delete(&mut portal, name), DeleteOutcome::Missing, "{name:?}");
    }
    assert!(
        service.dir.join("Library").join("Staged.tmp").is_dir(),
        "a staging folder is never touched"
    );
    assert!(service.dir.join("Library").join("kept").is_dir(), "another theme stays");
    // The service logs before it answers, but the log file is written by a thread of its own and can lag behind.
    wait_for_service_log(&service, "reason=\"not a library folder\"", 10);
}

/// A selected and running theme is never deleted (D-27): the service answers Playing from its own runtime view, queues
/// nothing, and the folder stays. It plays a GIF on the built-in renderer from a scratch data folder.
#[test]
fn themes_delete_of_the_playing_theme_is_refused() {
    const NAME: &str = "themes_delete_of_the_playing_theme_is_refused";
    if !service_runs(NAME) || !needs(NAME, Need::BuiltInGif) {
        return;
    }
    let service = service("themes-delete-playing");
    write_gif_theme(&service, "gif-anim");
    let (mut portal, _) = PortalClient::hello(&service, None);
    assert_eq!(use_theme(&mut portal, "gif-anim"), UseOutcome::Applied);
    wait_for_engine_starts_on_every_slot(&service, 1);

    assert_eq!(delete(&mut portal, "gif-anim"), DeleteOutcome::Playing);

    assert!(
        service
            .dir
            .join("Library")
            .join("gif-anim")
            .join("SucroseInfo.json")
            .is_file(),
        "the folder stays whole"
    );
    let log = service_log(&service);
    assert!(log.contains("theme delete refused folder=gif-anim"), "{log}");
    assert!(log.contains("reason=\"playing\""), "{log}");
    assert!(
        !log.contains("theme worker started"),
        "a refused delete queues nothing: {log}"
    );
}

/// Moves one scratch theme folder into the REAL recycle bin of this machine (the bin cannot be faked in a running service):
/// the folder is made here under the target directory and its name says it is a Sucrose test, so the maintainer can empty
/// it from the bin. Its property files are deleted for good. Run it once, never in a loop.
#[test]
#[ignore = "moves a scratch theme folder into the real recycle bin"]
#[allow(clippy::print_stderr)]
fn themes_delete_live_moves_a_scratch_theme_to_the_bin() {
    const NAME: &str = "themes_delete_live_moves_a_scratch_theme_to_the_bin";
    if !service_runs(NAME) {
        return;
    }
    let folder = format!("SucroseTestScratchTheme{}", std::process::id());
    let service = service("themes-delete-live");
    write_gif_theme(&service, &folder);
    // The theme's property files: its cache file and two working copies of the service's own Properties folder.
    let cache = service.dir.join("Cache").join("Properties");
    let copies = service.dir.join("Properties");
    fs::create_dir_all(&cache).expect("the cache folder can be created");
    fs::create_dir_all(&copies).expect("the properties folder can be created");
    let files = [
        cache.join(format!("{folder}.json")),
        copies.join(format!("{folder}Base")),
        copies.join(format!("{folder}WebView")),
    ];
    for file in &files {
        fs::write(file, b"{}").expect("a property file can be written");
    }
    let (mut portal, _) = PortalClient::hello(&service, None);

    let outcome = delete(&mut portal, &folder);

    assert_eq!(outcome, DeleteOutcome::Deleted);
    assert!(
        !service.dir.join("Library").join(&folder).exists(),
        "the folder is out of the library"
    );
    for file in &files {
        assert!(!file.exists(), "{} is deleted", file.display());
    }
    let log = wait_for_service_log(&service, &format!("theme deleted folder={folder}"), 10);
    assert!(log.contains("theme worker started"), "{log}");
    eprintln!("{NAME}: the folder {folder} is in the recycle bin now; the maintainer may empty it");
}

/// The folder the measurement drivers keep their data under: `target/measure-drivers/<name>`, emptied by the driver that owns it.
fn driver_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/measure-drivers")
        .join(name)
}

/// A service for a measurement driver: its own data folder, telemetry off and nothing started by itself (Library Start off).
fn driver_service(name: &str) -> TestService {
    TestService::start_at(
        driver_dir(name),
        &json!({ "General": { "TelemetryData": false }, "Engine": { "Gif": "XavierLive", "LibraryStart": false } }),
    )
}

/// Seconds a driver lets the service rest before its work: the measurement beside it reads the service's level before the work.
const REST_BEFORE_SECS: u64 = 10;

/// Seconds a driver keeps the service alive after `theme worker stopped`: the service is killed when the test ends, so without
/// this window a measurement beside the driver could never read the level after the worker is gone.
const REST_AFTER_SECS: u64 = 40;

/// Says what the driver is waiting for and sleeps `seconds`, so a measurement that runs beside it samples the service at rest.
#[allow(clippy::print_stderr)]
fn driver_rest(when: &str, seconds: u64) {
    eprintln!("measure driver resting {when} {seconds}s");
    std::thread::sleep(Duration::from_secs(seconds));
}

/// Says that a driver finished, waits for the theme worker to end after its idle time and then keeps the service alive for
/// `REST_AFTER_SECS`, so a measurement that runs beside it sees the service go back to rest (05-54 reads `theme worker stopped`
/// after `measure driver done`, and the samples after it).
#[allow(clippy::print_stderr)]
fn driver_done(service: &TestService, what: &str) {
    eprintln!("measure driver done {what}");
    wait_for_service_log(service, "theme worker stopped", 60);
    eprintln!("measure driver rested");
    driver_rest("after the worker stopped", REST_AFTER_SECS);
}

/// A Video create with the generated preview from the tone fixture, for the measurements of 05-54 (M1): ignored, so no CI run
/// and no `cargo xtask ci` runs it. Needs the fixture `cargo xtask synth-library --media-fixtures` makes (or `SUCROSE_TEST_VIDEO`).
#[test]
#[ignore = "a measurement driver for 05-54, not a check"]
fn themes_measure_create_video() {
    const NAME: &str = "themes_measure_create_video";
    if !service_runs(NAME) {
        return;
    }
    let tone = tone_video();
    let service = driver_service("create-video");
    let (mut portal, _) = PortalClient::hello(&service, None);
    driver_rest("before the create", REST_BEFORE_SECS);
    let source = service.dir.join("Tone Clip.avi");
    fs::copy(&tone, &source).expect("the video source");

    let started = Instant::now();
    let stages = create(
        &mut portal,
        create_view(WallpaperType::Video, &source.to_string_lossy()),
    );

    let Some(CreateStageView::Done { folder }) = stages.last() else {
        panic!("the create ends Done: {stages:?}");
    };
    let theme = service.dir.join("Library").join(folder);
    assert!(theme.join("Preview.gif").is_file());
    driver_done(
        &service,
        &format!("create-video folder={folder} ms={}", started.elapsed().as_millis()),
    );
}

/// The size of the archive `themes_measure_import_large` imports: about 300 MB of bytes that do not compress.
const LARGE_ARCHIVE_BYTES: u64 = 300 * 1024 * 1024;

/// Writes `bytes` pseudo-random bytes to `path` with a xorshift, a megabyte at a time (nothing a deflate encoder can shrink).
fn write_random(path: &Path, bytes: u64) {
    use std::io::Write as _;

    let mut file = fs::File::create(path).expect("the large file can be created");
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut block = vec![0_u8; 1024 * 1024];
    let mut left = bytes;
    while left > 0 {
        for word in block.as_chunks_mut::<8>().0 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *word = state.to_le_bytes();
        }
        let take = usize::try_from(left.min(block.len() as u64)).expect("a block fits usize");
        file.write_all(&block[..take]).expect("the large file can be written");
        left -= take as u64;
    }
}

/// An import of a generated archive of about 300 MB that compresses poorly, for the measurements of 05-54 (M2): ignored, so no CI
/// run and no `cargo xtask ci` runs it. The archive is built once into `target/measure-drivers/large.zip`.
#[test]
#[ignore = "a measurement driver for 05-54, not a check"]
fn themes_measure_import_large() {
    const NAME: &str = "themes_measure_import_large";
    if !service_runs(NAME) {
        return;
    }
    let archive = driver_dir("").join("large.zip");
    if !archive.is_file() {
        let source = driver_dir("large-source");
        let _ = fs::remove_dir_all(&source);
        fs::create_dir_all(&source).expect("the source folder can be created");
        let info = json!({
            "AppVersion": "1.0.0.0",
            "Version": "1.0.0.0",
            "Title": "Large import fixture",
            "Thumbnail": "thumbnail.png",
            "Preview": "preview.gif",
            "Description": "A theme of about 300 MB made to measure an import.",
            "Author": "Sucrose",
            "License": null,
            "Contact": "https://example.com/import",
            "Type": 0,
            "Source": "animation.gif",
            "Tags": ["fixture"],
            "Arguments": null,
        });
        fs::write(
            source.join("SucroseInfo.json"),
            serde_json::to_vec_pretty(&info).expect("the theme info encodes"),
        )
        .expect("the theme info can be written");
        for file in ["thumbnail.png", "preview.gif"] {
            fs::write(source.join(file), file.as_bytes()).expect("a theme file can be written");
        }
        write_random(&source.join("animation.gif"), LARGE_ARCHIVE_BYTES);
        compress_theme(&source, &archive).expect("the large theme is compressed");
        fs::remove_dir_all(&source).expect("the large source is removed");
    }
    let service = driver_service("import-large");
    let (mut portal, _) = PortalClient::hello(&service, None);
    driver_rest("before the import", REST_BEFORE_SECS);

    let started = Instant::now();
    let events = import_within(
        &mut portal,
        &[archive.to_string_lossy().into_owned()],
        Duration::from_secs(300),
    );

    assert_eq!(
        events.last(),
        Some(&PortalEvent::ImportDone { imported: 1, total: 1 }),
        "{events:?}"
    );
    driver_done(&service, &format!("import-large ms={}", started.elapsed().as_millis()));
}
