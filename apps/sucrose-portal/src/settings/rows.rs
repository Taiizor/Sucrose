//! The settings completeness table (UI-04, 05-RESEARCH T2): one entry per row of `docs/legacy/portal.md` section 4, in the
//! legacy order, naming the round of phase 5 that owns the row. Each page lists the keys of the rows it shows in its `KEYS`,
//! and tests hold the three together. A test per page draws the page in a test window and reads the keys of the rows it
//! lays out, in order (a row's title and a footer line's label by themselves, a footer checkbox or a switch that stands for
//! a row through `row::named`); they must be the page's `KEYS` and its rows in the table, in the table order. `KEYS` must
//! hold every row the table promises up to `CURRENT_ROUND` and nothing the table does not list or does not port. So a row
//! that a round promised and a page does not draw fails a test, and so does a row a page draws that the table or its `KEYS`
//! does not list, or rows in another order. The table lists the rows of later rounds too and they are not shown (UI-SPEC
//! "Delivery slices": no disabled placeholders); `CURRENT_ROUND` is the last round all of whose rows must exist.

use super::SettingsTab;

/// A settings page of the legacy Portal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// The General page.
    General,
    /// The Personal page.
    Personal,
    /// The Performance page.
    Performance,
    /// The Wallpaper page.
    Wallpaper,
    /// The System page: action buttons only; its tab came with Round D (05-69).
    System,
    /// The Other page.
    Other,
    /// The Donate page: not ported.
    Donate,
}

impl Page {
    /// The pages in the legacy order of `portal.md` section 4.
    pub const ALL: [Self; 7] = [
        Self::General,
        Self::Personal,
        Self::Performance,
        Self::Wallpaper,
        Self::System,
        Self::Other,
        Self::Donate,
    ];

    /// The tab that shows the page, `None` for a page that has no tab in this phase.
    pub fn tab(self) -> Option<SettingsTab> {
        match self {
            Self::General => Some(SettingsTab::General),
            Self::Personal => Some(SettingsTab::Personal),
            Self::Performance => Some(SettingsTab::Performance),
            Self::Wallpaper => Some(SettingsTab::Wallpaper),
            Self::System => Some(SettingsTab::System),
            Self::Other => Some(SettingsTab::Other),
            Self::Donate => None,
        }
    }
}

/// Who builds a row: a finished phase, a round of phase 5, or nobody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// Phase 3 (the first settings pages): in the Portal.
    Phase3,
    /// Phase 4 (performance rules, wallpaper engines, sound, developer tools): in the Portal.
    Phase4,
    /// Round A of phase 5 (plans 05-01 to 05-20).
    RoundA,
    /// Round B of phase 5 (the store).
    RoundB,
    /// Round C of phase 5 (theme authoring and cycling).
    RoundC,
    /// Round D of phase 5 (data, hooks, the System page).
    RoundD,
    /// Round E of phase 5 (updates); the last round that adds a settings row.
    RoundE,
    /// Not ported: the row has no counterpart in the rewrite (the note says why).
    NotPorted,
}

impl Owner {
    /// The position of a round of phase 5 (`A` is 1); `None` for a finished phase and for a row that is not ported.
    fn round(self) -> Option<u8> {
        match self {
            Self::RoundA => Some(1),
            Self::RoundB => Some(2),
            Self::RoundC => Some(3),
            Self::RoundD => Some(4),
            Self::RoundE => Some(5),
            Self::Phase3 | Self::Phase4 | Self::NotPorted => None,
        }
    }

    /// Whether a row of this owner must be shown once phase 5 has reached `current`: a finished phase always, a round
    /// when it is `current` or an earlier one, never a row that is not ported.
    pub fn is_built(self, current: Self) -> bool {
        match (self, self.round()) {
            (Self::NotPorted, _) => false,
            (_, None) => true,
            (_, Some(round)) => current.round().is_some_and(|now| round <= now),
        }
    }
}

/// One row of the table.
#[derive(Debug, Clone, Copy)]
pub struct SettingRowSpec {
    /// The page the row belongs to.
    pub page: Page,
    /// The legacy localization key of the row's own text: the title of a row, the label of a control that sits in a row's
    /// footer. Two controls never share one.
    pub key: &'static str,
    /// Who builds it.
    pub owner: Owner,
    /// Why it is not ported, or what differs from the legacy page; empty for a plain row.
    pub note: &'static str,
}

/// The last round all of whose rows must exist in the Portal. A plan that adds a row of a later round registers it in its
/// page's `KEYS` in table order and moves nothing else: a registered row of any round passes the tests, a row that is not
/// ported or not in the table fails. The plan that lands the last row of a round moves `CURRENT_ROUND` to that round (and
/// the pin in `setting_rows_only_the_rounds_up_to_the_current_one_are_required` with it); Round E's last row moves it to
/// `RoundE`, and UI-04 is complete then.
pub const CURRENT_ROUND: Owner = Owner::RoundE;

const fn row(page: Page, key: &'static str, owner: Owner, note: &'static str) -> SettingRowSpec {
    SettingRowSpec { page, key, owner, note }
}

/// Every row of `portal.md` section 4, page by page in the legacy order, plus the rows the rewrite added (their notes say
/// so). The keys are the legacy keys of the Portal's own strings.
pub const SETTING_ROWS: &[SettingRowSpec] = &[
    row(
        Page::General,
        "Portal.GeneralSettingPage.ApplicationLanguage",
        Owner::RoundA,
        "Application Language: the 25 legacy languages (05-07).",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.ThemeMode",
        Owner::Phase3,
        "Rust addition, not a row of the legacy page: the legacy window flips the theme from its title bar (portal.md section 1); the Rust page keeps the choice of Light, Dark and System here.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.ApplicationStartup",
        Owner::RoundA,
        "None and Normal come from Phase 3; the Priority and Scheduler choices are Round A (05-08 to 05-10).",
    ),
    row(Page::General, "Portal.GeneralSettingPage.NotifyIcon", Owner::Phase3, ""),
    row(
        Page::General,
        "Portal.GeneralSettingPage.NotifyIcon.NotifyExit",
        Owner::Phase3,
        "Footer checkbox of Notification Area Icon.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.WindowBackdrop",
        Owner::Phase3,
        "",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.WindowBackdrop.BackgroundImage.Select",
        Owner::Phase3,
        "Footer: the Select and Remove buttons of the background image.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.WindowBackdrop.BackdropStretch",
        Owner::Phase3,
        "Footer of Window Backdrop.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.WindowBackdrop.BackdropOpacity",
        Owner::Phase3,
        "Footer of Window Backdrop.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.EngineVolume",
        Owner::Phase4,
        "",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.EngineVolume.VolumeDesktop",
        Owner::Phase4,
        "Footer checkbox of Engine Volume.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.EngineVolume.VolumeActive",
        Owner::Phase4,
        "Footer checkbox of Engine Volume.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.EngineVolume.VolumeSensitivity",
        Owner::Phase4,
        "Footer of Engine Volume.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.PrivateLibrary",
        Owner::Phase3,
        "Library Location.",
    ),
    row(
        Page::General,
        "Portal.GeneralSettingPage.PrivateLibrary.LibraryMove",
        Owner::Phase3,
        "Footer checkbox of Library Location.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Server",
        Owner::NotPorted,
        "Store Server: the GitHub integrations are removed (D-020), the store has one server.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Duration",
        Owner::RoundB,
        "Store Refresh.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.StoreStart",
        Owner::RoundB,
        "Auto Start (store).",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Adult",
        Owner::RoundB,
        "Unsafe Content.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Confirm",
        Owner::RoundC,
        "Deletion Confirmation.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Delete",
        Owner::Phase3,
        "Corrupt Themes.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.LibraryStart",
        Owner::RoundC,
        "Auto Start (created theme).",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Preview",
        Owner::Phase3,
        "Theme Preview.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Preview.StorePreview",
        Owner::RoundB,
        "Footer switch of Theme Preview.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Preview.StorePreviewHide",
        Owner::RoundB,
        "Footer switch of Theme Preview.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Preview.LibraryPreview",
        Owner::Phase3,
        "Footer switch of Theme Preview (since Round B it follows the store's two switches, as the legacy page has it).",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Preview.LibraryPreviewHide",
        Owner::Phase3,
        "Footer switch of Theme Preview.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Adaptive",
        Owner::Phase3,
        "Adaptive Layout.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Adaptive.AdaptiveMargin",
        Owner::Phase3,
        "Footer of Adaptive Layout.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Adaptive.AdaptiveLayout",
        Owner::Phase3,
        "Footer of Adaptive Layout.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Sort",
        Owner::Phase3,
        "Library Sorting.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Sort.SortMode",
        Owner::Phase3,
        "Footer of Library Sorting.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Sort.SortKind",
        Owner::Phase3,
        "Footer of Library Sorting.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Store",
        Owner::RoundB,
        "Store Pagination.",
    ),
    row(
        Page::Personal,
        "Portal.PersonalSettingPage.Library",
        Owner::Phase3,
        "Library Pagination.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Counter",
        Owner::Phase4,
        "Performance Counters.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Pause",
        Owner::Phase4,
        "Pause Rule.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Communication",
        Owner::NotPorted,
        "Communication Type: the rewrite has no Pipe, Signal or Transmission channel (Phase 4 D-26).",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Processor",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Processor.ProcessorUsage",
        Owner::Phase4,
        "Footer of Processor Usage.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Graphic",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Graphic.GraphicAdapter",
        Owner::Phase4,
        "Footer of Graphics Usage.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Graphic.GraphicUsage",
        Owner::Phase4,
        "Footer of Graphics Usage.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Memory",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Memory.MemoryUsage",
        Owner::Phase4,
        "Footer of Memory Usage.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Network",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Network.NetworkAdapter",
        Owner::Phase4,
        "Footer of Network Usage.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Network.NetworkUpload",
        Owner::Phase4,
        "Footer of Network Usage.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Network.NetworkDownload",
        Owner::Phase4,
        "Footer of Network Usage.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Network.NetworkPing",
        Owner::Phase4,
        "Footer of Network Usage.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Lock",
        Owner::Phase4,
        "Session Lock.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Sleep",
        Owner::Phase4,
        "Sleep Mode.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Console",
        Owner::Phase4,
        "User Switch.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Session",
        Owner::Phase4,
        "Log Out.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.ScreenSaver",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Battery",
        Owner::Phase4,
        "Battery Power.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Battery.BatteryUsage",
        Owner::Phase4,
        "Footer of Battery Power.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.BatterySaver",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Virtual",
        Owner::Phase4,
        "Virtualization.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Remote",
        Owner::Phase4,
        "Remote Desktop.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.FullScreen",
        Owner::Phase4,
        "Full Screen Mode.",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.FullScreen.Scope",
        Owner::Phase4,
        "Rust addition, not a row of the legacy page: the Affects select of Full Screen Mode (screen or all).",
    ),
    row(
        Page::Performance,
        "Portal.PerformanceSettingPage.Focus",
        Owner::Phase4,
        "Focus Mode.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.InputMode",
        Owner::Phase4,
        "Interaction Method.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.InputMode.InputModule",
        Owner::Phase4,
        "Footer of Interaction Method.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.InputMode.InputDesktop",
        Owner::Phase4,
        "Footer checkbox of Interaction Method.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.InputMode.DesktopIcon",
        Owner::RoundA,
        "Hide desktop icons: footer checkbox of Interaction Method, live state, not stored (05-11).",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.ScreenLayout",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.StretchMode",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.StayAwake",
        Owner::RoundA,
        "05-11.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.CrashMode",
        Owner::NotPorted,
        "Crash Mode: the shell restart recovery is always on and event driven (Phase 2 D-11), the legacy switch is ignored.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.LoopMode",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.ShuffleMode",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.DisableSlideshowLive",
        Owner::RoundA,
        "Windows Slideshow (05-12).",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.BackgroundImage",
        Owner::RoundA,
        "Background Image (05-12).",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow",
        Owner::RoundA,
        "Disable Windows slideshow: footer checkbox of Background Image, its own key (05-12).",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.HardwareAcceleration",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.GifPlayer",
        Owner::Phase4,
        "Gif Player.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.VideoPlayer",
        Owner::Phase4,
        "",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.UrlPlayer",
        Owner::Phase4,
        "Url Engine.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.WebPlayer",
        Owner::Phase4,
        "Web Engine.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.YouTubePlayer",
        Owner::Phase4,
        "YouTube Engine.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.ApplicationPlayer",
        Owner::Phase4,
        "Application Engine.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.Certificates",
        Owner::Phase4,
        "Rust addition, not a row of the legacy page: Allow invalid certificates (D-12).",
    ),
    row(
        Page::Wallpaper,
        "Portal.Enum.EngineType.WebView2",
        Owner::Phase4,
        "Rust addition, not a row of the legacy page: the WebView2 row of the Web Engine Settings group, its status line and its Arguments editor. On macOS the row is titled WKWebView and says in place of the editor that it has no command-line switches.",
    ),
    row(
        Page::Wallpaper,
        "Portal.WallpaperSettingPage.SmartScreen",
        Owner::Phase4,
        "Rust addition, not a row of the legacy page: the WebView2 SmartScreen switch (D-041). On macOS it is disabled and says Not available on macOS. in place of the Microsoft hint.",
    ),
    row(
        Page::Wallpaper,
        "Portal.Enum.EngineType.Cef",
        Owner::Phase4,
        "Rust addition, not a row of the legacy page: the CEF row of the Web Engine Settings group, its status line and its Arguments editor.",
    ),
    row(
        Page::System,
        "Portal.SystemSettingPage.LogTemporary",
        Owner::RoundD,
        "Log Files.",
    ),
    row(
        Page::System,
        "Portal.SystemSettingPage.CacheTemporary",
        Owner::RoundD,
        "Clear Cache.",
    ),
    row(
        Page::System,
        "Portal.SystemSettingPage.StoreTemporary",
        Owner::RoundD,
        "Clear Store.",
    ),
    row(
        Page::System,
        "Portal.SystemSettingPage.LibraryTemporary",
        Owner::RoundD,
        "Clear Library.",
    ),
    row(
        Page::System,
        "Portal.SystemSettingPage.SettingBackup",
        Owner::RoundD,
        "Backup Settings.",
    ),
    row(
        Page::System,
        "Portal.SystemSettingPage.SettingReset",
        Owner::RoundD,
        "Reset Settings.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.ReportData",
        Owner::RoundD,
        "Automatic Error Reporting.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.StatisticsData",
        Owner::RoundD,
        "Share Usage Statistics.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.InstallationId",
        Owner::RoundD,
        "Rust addition, not a row of the legacy page: the random installation ID of D-43 with Copy ID and Make New ID.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.DiscordHook",
        Owner::RoundD,
        "Hook: Discord.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.DiscordHook.DiscordRefresh",
        Owner::RoundD,
        "Footer of Discord.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.DiscordHook.DiscordDelay",
        Owner::RoundD,
        "Footer of Discord.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Agent",
        Owner::RoundA,
        "Internet Agent: read-only, selectable, shown up to 100 characters (05-13).",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Key",
        Owner::NotPorted,
        "Personal Access Token: the GitHub integrations are removed (D-020).",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Server",
        Owner::NotPorted,
        "Update Server: the GitHub integrations are removed (D-020), updates have one server.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Module",
        Owner::NotPorted,
        "Update Module: migrated and hidden (D-13); the rewrite has one update module.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Channel",
        Owner::RoundE,
        "Update Channel.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Update",
        Owner::RoundE,
        "Update Method.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Update.Limit",
        Owner::RoundE,
        "Footer of Update Method: Download Bandwidth Limit.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Auto",
        Owner::RoundE,
        "Automatic Update.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Auto.Update",
        Owner::RoundE,
        "Footer of Automatic Update.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Developer",
        Owner::Phase4,
        "Developer Tools.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Developer.DeveloperMode",
        Owner::Phase4,
        "Footer switch of Developer Tools.",
    ),
    row(
        Page::Other,
        "Portal.OtherSettingPage.Developer.DeveloperPort",
        Owner::Phase4,
        "Footer of Developer Tools.",
    ),
    row(
        Page::Donate,
        "Portal.DonateSettingPage.DonateMenu",
        Owner::NotPorted,
        "Donate Menu: the page is not reachable in the legacy Portal and Donate is removed (D-023).",
    ),
    row(
        Page::Donate,
        "Portal.DonateSettingPage.Advertising",
        Owner::NotPorted,
        "Advertising Support: removed (D-023).",
    ),
    row(
        Page::Donate,
        "Portal.DonateSettingPage.Advertising.AdvertisingDelay",
        Owner::NotPorted,
        "Ad Delay: removed (D-023).",
    ),
];

/// The keys a page registers (its `KEYS`), `None` for a page that has no tab in this phase.
pub fn registered(page: Page) -> Option<&'static [&'static str]> {
    match page {
        Page::General => Some(super::general::KEYS),
        Page::Personal => Some(super::personal::KEYS),
        Page::Performance => Some(super::performance::KEYS),
        Page::Wallpaper => Some(super::wallpaper::KEYS),
        Page::Other => Some(super::other::KEYS),
        Page::System => Some(super::system::KEYS),
        Page::Donate => None,
    }
}

/// The keys `page` is expected to register when it registers `keys`, in the table order: the rows built by
/// `CURRENT_ROUND` and the rows of a later round that the page already shows (a round adds its rows one plan at a time).
pub fn expected(page: Page, keys: &[&str]) -> Vec<&'static str> {
    SETTING_ROWS
        .iter()
        .filter(|spec| spec.page == page && (spec.owner.is_built(CURRENT_ROUND) || keys.contains(&spec.key)))
        .map(|spec| spec.key)
        .collect()
}

/// The keys of the rows a page drew in the frame whose localization log is `log`, in the order the page laid them out:
/// each text noted under `row::SHOWN_NOTE` (a row's title, a footer line's label, a `row::named` control) read back to
/// the localization key that gave it in the same frame.
///
/// # Panics
///
/// When no key gave a drawn text, or a text several keys gave is drawn more often than they gave it.
pub fn drawn(log: &[(String, String)]) -> Vec<&str> {
    let mut seen: Vec<&str> = Vec::new();
    log.iter()
        .filter(|(note, _)| note == super::row::SHOWN_NOTE)
        .map(|(_, text)| {
            // The keys that gave this text, in the order the page first asked for them.
            let mut keys: Vec<&str> = Vec::new();
            for (key, shown) in log {
                // A localization key has a dot; the notes of the row helpers have none.
                if shown == text && key.contains('.') && !keys.contains(&key.as_str()) {
                    keys.push(key);
                }
            }
            // Two keys can share one English text ("Hide Details:" of the store's and the library's preview). The page builds
            // its rows in the order it draws them, so the nth drawing of the text belongs to the nth key that gave it.
            let nth = seen.iter().filter(|known| **known == text.as_str()).count();
            seen.push(text);
            match keys.as_slice() {
                [] => panic!("no localization key gave the drawn text {text:?}"),
                [key] => *key,
                several => several
                    .get(nth)
                    .copied()
                    .unwrap_or_else(|| panic!("the text {text:?} is drawn {} times and {several:?} gave it", nth + 1)),
            }
        })
        .collect()
}

/// Asserts that the rows `page` drew in the frame of `log` are its rows in the table, in the table order, and its `KEYS`.
///
/// # Panics
///
/// When they are not.
pub fn assert_drawn(page: Page, log: &[(String, String)]) {
    let drawn = drawn(log);
    assert_eq!(
        drawn,
        expected(page, &drawn),
        "{page:?}: the rows the page draws, in order, against the table"
    );
    assert_eq!(
        drawn,
        registered(page).unwrap_or_default(),
        "{page:?}: the rows the page draws, in order, against its KEYS"
    );
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, Context, Render, TestAppContext, Window};
    use sucrose_ipc::portal::PortalSettings;

    use super::{CURRENT_ROUND, Owner, Page, SETTING_ROWS, assert_drawn, expected, registered};
    use crate::{
        background::BackgroundImage,
        i18n::test_log,
        ipc::ServiceLink,
        settings::{
            general::GeneralPage,
            other::OtherPage,
            performance::PerformancePage,
            personal::PersonalPage,
            system::SystemPage,
            wallpaper::{self, WallpaperPage},
        },
    };

    /// The source text of the page's module.
    fn source(page: Page) -> Option<&'static str> {
        match page {
            Page::General => Some(include_str!("general.rs")),
            Page::Personal => Some(include_str!("personal.rs")),
            Page::Performance => Some(include_str!("performance.rs")),
            Page::Wallpaper => Some(include_str!("wallpaper.rs")),
            Page::Other => Some(include_str!("other.rs")),
            Page::System => Some(include_str!("system.rs")),
            Page::Donate => None,
        }
    }

    /// The keys of `page` that the table says must be shown now, in the table order.
    fn built(page: Page) -> Vec<&'static str> {
        SETTING_ROWS
            .iter()
            .filter(|spec| spec.page == page && spec.owner.is_built(CURRENT_ROUND))
            .map(|spec| spec.key)
            .collect()
    }

    /// The keys of `keys` that `page` may not register: a key the table does not list for the page, or a row that is not
    /// ported. A row of any round may be registered.
    fn not_allowed(page: Page, keys: &[&str]) -> Vec<String> {
        let mut refused = Vec::new();
        for key in keys {
            match SETTING_ROWS.iter().find(|spec| spec.page == page && spec.key == *key) {
                Some(spec) if spec.owner != Owner::NotPorted => {}
                Some(_) => refused.push(format!("{key} (not ported)")),
                None => refused.push((*key).to_owned()),
            }
        }
        refused
    }

    #[test]
    fn setting_rows_up_to_the_current_round_have_rows() {
        let mut missing = Vec::new();
        for spec in SETTING_ROWS.iter().filter(|spec| spec.owner.is_built(CURRENT_ROUND)) {
            match registered(spec.page) {
                Some(keys) if keys.contains(&spec.key) => {}
                _ => missing.push(spec.key),
            }
        }
        assert!(
            missing.is_empty(),
            "rows the table promises and no page registers: {missing:?}"
        );
    }

    #[test]
    fn setting_rows_every_round_d_row_is_registered_by_its_page() {
        // The Round D rows of the System page and of the Other page (05-69, 05-56 and 05-66, 05-70), by key.
        let system = [
            "Portal.SystemSettingPage.LogTemporary",
            "Portal.SystemSettingPage.CacheTemporary",
            "Portal.SystemSettingPage.StoreTemporary",
            "Portal.SystemSettingPage.LibraryTemporary",
            "Portal.SystemSettingPage.SettingBackup",
            "Portal.SystemSettingPage.SettingReset",
        ];
        let other = [
            "Portal.OtherSettingPage.ReportData",
            "Portal.OtherSettingPage.StatisticsData",
            "Portal.OtherSettingPage.InstallationId",
            "Portal.OtherSettingPage.DiscordHook",
            "Portal.OtherSettingPage.DiscordHook.DiscordRefresh",
            "Portal.OtherSettingPage.DiscordHook.DiscordDelay",
        ];
        for (page, keys) in [(Page::System, system.as_slice()), (Page::Other, other.as_slice())] {
            let registered = registered(page).expect("the page has a tab");
            for key in keys {
                let spec = SETTING_ROWS
                    .iter()
                    .find(|spec| spec.key == *key)
                    .unwrap_or_else(|| panic!("{key} is not in the table"));
                assert_eq!(spec.page, page, "{key}");
                assert_eq!(spec.owner, Owner::RoundD, "{key}");
                assert!(registered.contains(key), "{page:?} does not register {key}");
            }
            // The list is the whole Round D set of the page: a Round D row the list lacks is a row this test does not look at.
            let in_table: Vec<&str> = SETTING_ROWS
                .iter()
                .filter(|spec| spec.page == page && spec.owner == Owner::RoundD)
                .map(|spec| spec.key)
                .collect();
            assert_eq!(in_table, keys, "{page:?}: the Round D rows of the table");
        }
        // From now on a Round D row is a required one.
        assert!(Owner::RoundD.is_built(CURRENT_ROUND));
    }

    #[test]
    fn setting_rows_every_round_e_row_is_registered_by_its_page() {
        // The Round E rows of the Other page (05-83), by key: the Update group. Update Module and Update Server stay NotPorted.
        let other = [
            "Portal.OtherSettingPage.Channel",
            "Portal.OtherSettingPage.Update",
            "Portal.OtherSettingPage.Update.Limit",
            "Portal.OtherSettingPage.Auto",
            "Portal.OtherSettingPage.Auto.Update",
        ];
        let registered = registered(Page::Other).expect("the page has a tab");
        for key in other {
            let spec = SETTING_ROWS
                .iter()
                .find(|spec| spec.key == key)
                .unwrap_or_else(|| panic!("{key} is not in the table"));
            assert_eq!(spec.page, Page::Other, "{key}");
            assert_eq!(spec.owner, Owner::RoundE, "{key}");
            assert!(registered.contains(&key), "the Other page does not register {key}");
        }
        // The list is the whole Round E set of the table: a Round E row the list lacks is a row this test does not look at.
        let in_table: Vec<&str> = SETTING_ROWS
            .iter()
            .filter(|spec| spec.owner == Owner::RoundE)
            .map(|spec| spec.key)
            .collect();
        assert_eq!(in_table, other, "the Round E rows of the table");
        for hidden in ["Portal.OtherSettingPage.Module", "Portal.OtherSettingPage.Server"] {
            let spec = SETTING_ROWS
                .iter()
                .find(|spec| spec.key == hidden)
                .expect("in the table");
            assert_eq!(spec.owner, Owner::NotPorted, "{hidden} stays hidden (D-13, D-020)");
            assert!(!registered.contains(&hidden), "{hidden}");
        }
        // From now on a Round E row is a required one: every ported row of the table is drawn by its page (UI-04).
        assert!(Owner::RoundE.is_built(CURRENT_ROUND));
    }

    #[test]
    fn setting_rows_a_page_registers_no_key_the_table_does_not_list() {
        let mut unknown = Vec::new();
        for page in Page::ALL {
            unknown.extend(not_allowed(page, registered(page).unwrap_or_default()));
        }
        assert!(
            unknown.is_empty(),
            "keys a page registers against the table: {unknown:?}"
        );
    }

    #[test]
    fn setting_rows_a_page_registers_its_keys_in_the_table_order() {
        for page in Page::ALL {
            let shown = registered(page).unwrap_or_default();
            assert_eq!(
                shown,
                expected(page, shown),
                "{page:?}: the order of the page differs from the table"
            );
        }
    }

    /// The keys of `page` with `key` added at its place in the table order.
    fn with_key(page: Page, key: &'static str) -> Vec<&'static str> {
        let mut keys = registered(page).unwrap_or_default().to_vec();
        keys.push(key);
        keys.sort_by_key(|known| SETTING_ROWS.iter().position(|spec| spec.key == *known));
        keys
    }

    #[test]
    fn setting_rows_a_later_round_registers_its_rows_one_plan_at_a_time() {
        // A row of a round after the current one, on a page that has a tab (Store Refresh of Round B while Round A is
        // current). From Round E on every row is required and there is no such row.
        // One that no page registers yet: the Data rows are registered already (05-56) and this proves the registration of one that is not.
        let Some(later) = SETTING_ROWS.iter().find(|spec| {
            spec.page.tab().is_some()
                && spec.owner.round().is_some()
                && !spec.owner.is_built(CURRENT_ROUND)
                && !registered(spec.page).is_some_and(|keys| keys.contains(&spec.key))
        }) else {
            return;
        };
        // Registered in the table order, it passes while CURRENT_ROUND stays where it is.
        let added = with_key(later.page, later.key);
        assert!(not_allowed(later.page, &added).is_empty(), "{added:?}");
        assert_eq!(expected(later.page, &added), added);
        // Registered out of the table order, it fails.
        let mut misplaced: Vec<_> = added.iter().copied().filter(|key| *key != later.key).collect();
        let at = if added.first() == Some(&later.key) {
            misplaced.len()
        } else {
            0
        };
        misplaced.insert(at, later.key);
        assert_ne!(expected(later.page, &misplaced), misplaced, "{misplaced:?}");

        // A row that is not ported, or a key the table does not list, still fails.
        let not_ported = SETTING_ROWS
            .iter()
            .find(|spec| spec.page.tab().is_some() && spec.owner == Owner::NotPorted)
            .expect("a page with a tab lists a row that is not ported");
        let refused = not_allowed(not_ported.page, &with_key(not_ported.page, not_ported.key));
        assert_eq!(refused, [format!("{} (not ported)", not_ported.key)]);
        assert_eq!(
            not_allowed(Page::General, &["Portal.GeneralSettingPage.NotInTheTable"]),
            ["Portal.GeneralSettingPage.NotInTheTable"]
        );
    }

    #[test]
    fn setting_rows_the_table_lists_each_key_once_and_its_pages_in_the_legacy_order() {
        let mut seen = Vec::new();
        for spec in SETTING_ROWS {
            assert!(!seen.contains(&spec.key), "{} is listed twice", spec.key);
            seen.push(spec.key);
        }
        let order: Vec<Page> = SETTING_ROWS
            .iter()
            .map(|spec| spec.page)
            .fold(Vec::new(), |mut pages, page| {
                if pages.last() != Some(&page) {
                    pages.push(page);
                }
                pages
            });
        assert_eq!(
            order,
            Page::ALL,
            "each page is one run of rows, in the order of portal.md section 4"
        );
    }

    #[test]
    fn setting_rows_a_footer_control_has_its_own_key() {
        let key_of = |key: &str| {
            SETTING_ROWS
                .iter()
                .find(|spec| spec.page == Page::Wallpaper && spec.key == key)
                .unwrap_or_else(|| panic!("{key} is not in the table"))
        };
        // The two controls of one row are two entries, each with its own owner and key.
        let icons = key_of("Portal.WallpaperSettingPage.InputMode.DesktopIcon");
        let method = key_of("Portal.WallpaperSettingPage.InputMode");
        assert_ne!(icons.key, method.key);
        assert_eq!(icons.owner, Owner::RoundA);
        assert_eq!(method.owner, Owner::Phase4);
        let slideshow = key_of("Portal.WallpaperSettingPage.BackgroundImage.DisableSlideshow");
        let picture = key_of("Portal.WallpaperSettingPage.BackgroundImage");
        assert_ne!(slideshow.key, picture.key);
        assert_eq!(slideshow.owner, Owner::RoundA);
        assert_eq!(picture.owner, Owner::RoundA);
        // And each of them is registered in the order of the table: the footer after its row.
        let keys = wallpaper::KEYS;
        let at = |key: &str| keys.iter().position(|known| *known == key);
        assert!(at(icons.key) > at(method.key));
        assert!(at(slideshow.key) > at(picture.key));
    }

    #[test]
    fn setting_rows_the_installation_id_row_is_a_round_d_rust_addition() {
        let spec = SETTING_ROWS
            .iter()
            .find(|spec| spec.key == "Portal.OtherSettingPage.InstallationId")
            .expect("the table lists the Installation ID row");
        assert_eq!(spec.page, Page::Other);
        assert_eq!(spec.owner, Owner::RoundD);
        assert!(
            spec.note.contains("Rust addition") && spec.note.contains("D-43"),
            "{}",
            spec.note
        );
        // Registered by the Other page, right after Share Usage Statistics, in the table order.
        let keys = registered(Page::Other).expect("the Other page has a tab");
        let at = |key: &str| keys.iter().position(|known| *known == key);
        assert!(at(spec.key) > at("Portal.OtherSettingPage.StatisticsData"));
        assert!(at(spec.key) < at("Portal.OtherSettingPage.Agent"));
    }

    #[test]
    fn setting_rows_a_page_without_built_rows_is_not_shown() {
        for page in Page::ALL {
            let has_rows = !expected(page, registered(page).unwrap_or_default()).is_empty();
            assert_eq!(
                page.tab().is_some() && has_rows,
                page.tab().is_some(),
                "{page:?}: a tab with no row to show"
            );
        }
        // The System page has its tab since 05-69 and all six rows of Round D since 05-70.
        assert_eq!(Page::System.tab(), Some(super::SettingsTab::System));
        assert_eq!(built(Page::System), registered(Page::System).unwrap_or_default());
        assert_eq!(
            registered(Page::System).unwrap_or_default().len(),
            6,
            "Log Files, Clear Cache, Clear Store, Clear Library, Backup Settings and Reset Settings"
        );
        assert!(built(Page::Donate).is_empty());
    }

    #[test]
    fn setting_rows_only_the_rounds_up_to_the_current_one_are_required() {
        assert!(Owner::Phase3.is_built(Owner::RoundA));
        assert!(Owner::Phase4.is_built(Owner::RoundA));
        assert!(Owner::RoundA.is_built(Owner::RoundA));
        for later in [Owner::RoundB, Owner::RoundC, Owner::RoundD, Owner::RoundE] {
            assert!(!later.is_built(Owner::RoundA), "{later:?}");
            assert!(later.is_built(Owner::RoundE), "{later:?}");
        }
        assert!(Owner::RoundB.is_built(Owner::RoundC));
        assert!(!Owner::RoundD.is_built(Owner::RoundC));
        for round in [Owner::RoundA, Owner::RoundE] {
            assert!(!Owner::NotPorted.is_built(round));
        }
        assert_eq!(
            CURRENT_ROUND,
            Owner::RoundE,
            "the plan that lands a round's last row moves CURRENT_ROUND and this pin to that round; Round E completes UI-04"
        );
    }

    #[test]
    fn setting_rows_a_row_that_is_not_ported_says_why() {
        for spec in SETTING_ROWS.iter().filter(|spec| spec.owner == Owner::NotPorted) {
            assert!(!spec.note.trim().is_empty(), "{} has no reason", spec.key);
        }
        // A row the rewrite added carries its note too.
        for key in [
            "Portal.GeneralSettingPage.ThemeMode",
            "Portal.PerformanceSettingPage.FullScreen.Scope",
        ] {
            let spec = SETTING_ROWS.iter().find(|spec| spec.key == key).expect("listed");
            assert!(spec.note.contains("Rust addition"), "{key}: {}", spec.note);
        }
        // The decision a reason names is the one that made it: the always-on shell restart recovery is Phase 2 D-11
        // (Phase 4 D-11 is the engine fallback).
        let crash = SETTING_ROWS
            .iter()
            .find(|spec| spec.key == "Portal.WallpaperSettingPage.CrashMode")
            .expect("listed");
        assert!(crash.note.contains("Phase 2 D-11"), "{}", crash.note);
    }

    /// The text of a page's module without its tests and without its `KEYS` list.
    fn production_source(text: &str) -> String {
        let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap_or(text);
        match code.find("pub const KEYS") {
            Some(start) => {
                let end = code[start..].find("];").map_or(code.len(), |end| start + end + 2);
                format!("{}{}", &code[..start], &code[end..])
            }
            None => code.to_owned(),
        }
    }

    #[test]
    fn setting_rows_every_registered_key_is_used_by_its_page() {
        let mut unused = Vec::new();
        for page in Page::ALL {
            let (Some(keys), Some(text)) = (registered(page), source(page)) else {
                continue;
            };
            let code = production_source(text);
            for key in keys {
                if !code.contains(&format!("\"{key}\"")) {
                    unused.push(*key);
                }
            }
        }
        assert!(
            unused.is_empty(),
            "keys of a KEYS list that the page's code never uses: {unused:?}"
        );
    }

    #[test]
    fn setting_rows_every_key_has_english_text() {
        let legacy = include_str!("../../locales/legacy.en.yml");
        let rust = include_str!("../../locales/sucrose.en.yml");
        let mut missing = Vec::new();
        for spec in SETTING_ROWS {
            // The Donate page is not ported.
            if spec.page == Page::Donate {
                continue;
            }
            let entry = format!("\"{}\":", spec.key);
            if !legacy.contains(&entry) && !rust.contains(&entry) {
                missing.push(spec.key);
            }
        }
        assert!(
            missing.is_empty(),
            "keys of the table without English text: {missing:?}"
        );
    }

    /// The localization log of one frame of a page that the service reported the default settings to on a connected link,
    /// drawn in a test window. Every row the page shows is laid out in it: a row still loading draws no footer.
    fn frame_of<V: Render>(
        cx: &mut TestAppContext,
        build: impl FnOnce(ServiceLink, &mut Window, &mut Context<V>) -> V + 'static,
        ready: impl FnOnce(&mut V, &PortalSettings, &mut Window, &mut Context<V>),
    ) -> Vec<(String, String)> {
        cx.update(gpui_kit::init);
        let (link, _queue) = ServiceLink::recording();
        let (page, window) = cx.add_window_view(move |window, cx| build(link, window, cx));
        page.update_in(window, |page, window, cx| {
            ready(page, &PortalSettings::default(), window, cx);
        });
        window.run_until_parked();
        // Only the frame drawn now is read.
        test_log::start();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
        test_log::take()
    }

    #[test]
    fn setting_rows_two_keys_with_one_text_are_told_apart_by_their_order() {
        let note = |key: &str, text: &str| (key.to_owned(), text.to_owned());
        let log = vec![
            note("Portal.A.StoreHide", "Hide Details"),
            note("Portal.A.LibraryHide", "Hide Details"),
            note("Portal.A.StoreHide", "Hide Details"),
            note(super::super::row::SHOWN_NOTE, "Hide Details"),
            note(super::super::row::SHOWN_NOTE, "Other"),
            note(super::super::row::SHOWN_NOTE, "Hide Details"),
            note("Portal.A.Other", "Other"),
        ];
        assert_eq!(
            super::drawn(&log),
            ["Portal.A.StoreHide", "Portal.A.Other", "Portal.A.LibraryHide"]
        );
    }

    #[gpui_kit::test]
    fn setting_rows_the_general_page_draws_its_keys_in_the_table_order(cx: &mut TestAppContext) {
        // The Round A rows of the page are drawn whatever the OS offers: Priority and Scheduler are options of the
        // Startup select, not rows of their own.
        let log = frame_of(
            cx,
            |link, window, cx| {
                let background = cx.new(|cx| BackgroundImage::new(window, cx));
                GeneralPage::new(link, true, true, true, background, window, cx)
            },
            |page, settings, window, cx| {
                // The table holds the texts of Windows, the legacy ones: macOS names the menu bar in texts of its own.
                page.as_on("windows");
                page.set_connected(true, window, cx);
                page.load(settings, window, cx);
            },
        );
        assert_drawn(Page::General, &log);
    }

    #[gpui_kit::test]
    fn setting_rows_the_personal_page_draws_its_keys_in_the_table_order(cx: &mut TestAppContext) {
        let log = frame_of(cx, PersonalPage::new, |page, settings, window, cx| {
            page.set_connected(true, cx);
            page.load(settings, window, cx);
        });
        assert_drawn(Page::Personal, &log);
    }

    #[gpui_kit::test]
    fn setting_rows_the_performance_page_draws_its_keys_in_the_table_order(cx: &mut TestAppContext) {
        // The adapter lists are empty: their selects are disabled and their footer lines are drawn all the same.
        let log = frame_of(cx, PerformancePage::new, |page, settings, window, cx| {
            page.set_connected(true, cx);
            page.load(settings, window, cx);
        });
        assert_drawn(Page::Performance, &log);
    }

    #[gpui_kit::test]
    fn setting_rows_the_wallpaper_page_draws_its_keys_in_the_table_order(cx: &mut TestAppContext) {
        // Hide desktop icons, Stay Awake, Windows Slideshow, Background Image and Disable Windows slideshow are drawn
        // whatever the OS offers: where it lacks the capability the row says so and its control is off. The page is put on
        // Windows; nothing is written.
        // The table holds the texts of Windows, the legacy ones: macOS and Linux name the slideshow in texts of their own.
        let log = frame_of(cx, WallpaperPage::new, |page, settings, window, cx| {
            page.as_on("windows");
            page.set_connected(true, cx);
            page.load(settings, window, cx);
        });
        assert_drawn(Page::Wallpaper, &log);
    }

    #[gpui_kit::test]
    fn setting_rows_the_other_page_draws_its_keys_in_the_table_order(cx: &mut TestAppContext) {
        // No web wallpaper runs, so the Screen select of Open DevTools (not a row of the table) is not drawn.
        let log = frame_of(cx, OtherPage::new, |page, settings, window, cx| {
            page.set_connected(true, cx);
            page.load(settings, window, cx);
        });
        assert_drawn(Page::Other, &log);
    }

    #[gpui_kit::test]
    fn setting_rows_the_system_page_draws_its_keys_in_the_table_order(cx: &mut TestAppContext) {
        // The four rows of 05-69 are drawn once the service reported the settings; Backup Settings and Reset Settings follow in 05-70.
        let log = frame_of(
            cx,
            |link, _, cx| SystemPage::new(link, cx),
            |page, _, _, cx| {
                page.set_connected(true, cx);
                page.load(cx);
            },
        );
        assert_drawn(Page::System, &log);
    }
}
