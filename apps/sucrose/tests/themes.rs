//! Theme operations through a running service (Round C, THEM-01, THEM-03, THEM-04, D-27): the delete of a theme from the library,
//! the import of `.zip` themes and the creation of Url, YouTube, Gif and Video themes.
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
    PortalClient, TestService, service_log, service_runs, use_theme, wait_for_engine_starts_on_every_slot,
    wait_for_service_log, write_gif_theme,
};
use serde_json::json;
use sucrose_core::archive::{CompatibilityType, compress_theme};
use sucrose_core::{
    author::FieldError,
    theme::{WallpaperType, check_selected, read_info},
    version::app_version,
};
use sucrose_ipc::portal::{
    CreateFailure, CreateStageView, CreateThemeView, DeleteOutcome, ImportOutcome, PortalEvent, PortalRequest,
    UseOutcome,
};

/// How long the service gets to answer a delete.
const ANSWER_WAIT: Duration = Duration::from_secs(20);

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
    portal.request(&PortalRequest::ImportThemes { paths: paths.to_vec() });
    let mut seen = Vec::new();
    let deadline = Instant::now() + ANSWER_WAIT;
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
    panic!("no ImportDone within {ANSWER_WAIT:?}: {seen:?}");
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
/// 05-45 makes. Panics when neither exists, so a missing fixture is a failure and not a skipped proof.
fn tone_video() -> PathBuf {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_VIDEO") {
        return PathBuf::from(path);
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/preview-fixtures/Library/tone-video/tone.avi");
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
    assert!(
        service_log(&service).contains("reason=\"not a library folder\""),
        "the refusal is logged with its reason: {}",
        service_log(&service)
    );
}

/// A selected and running theme is never deleted (D-27): the service answers Playing from its own runtime view, queues
/// nothing, and the folder stays. It plays a GIF on the built-in renderer from a scratch data folder.
#[test]
fn themes_delete_of_the_playing_theme_is_refused() {
    const NAME: &str = "themes_delete_of_the_playing_theme_is_refused";
    if !service_runs(NAME) {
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
