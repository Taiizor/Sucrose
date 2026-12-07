//! The Portal's asset source: the default component icons plus the Lucide icons the Portal's pages add. Only the added
//! icons are embedded, not the whole catalog.

use std::borrow::Cow;

use gpui_kit::{AssetSource, SharedString};

// Add the icon of a new page here (Lucide names as in `gpui_kit::assets::IconName`).
gpui_kit::assets::icon_assets!(
    PageIcons,
    [
        ArrowLeft,
        Baby,
        BatteryFull,
        BatteryLow,
        BatteryMedium,
        BatteryWarning,
        BookOpen,
        Brain,
        Bug,
        Building2,
        Car,
        Cat,
        CircleAlert,
        CircleCheck,
        Clapperboard,
        ClipboardList,
        Clock,
        Cloud,
        CloudCheck,
        CloudDownload,
        CloudOff,
        CloudSun,
        Code,
        Contrast,
        Cpu,
        Crown,
        Download,
        EllipsisVertical,
        ExternalLink,
        Eye,
        EyeOff,
        FileText,
        Fish,
        FlaskConical,
        FolderOpen,
        FolderX,
        Gamepad2,
        Ghost,
        Globe,
        GraduationCap,
        Headphones,
        Heart,
        Hourglass,
        House,
        Image,
        ImageOff,
        Info,
        LayoutGrid,
        Leaf,
        Library,
        LibraryBig,
        Lightbulb,
        Lock,
        MessagesSquare,
        Minimize2,
        Monitor,
        MonitorOff,
        Moon,
        Mountain,
        Music,
        NotebookText,
        PackageX,
        PaintBucket,
        Palette,
        Pause,
        PenTool,
        Pipette,
        Plus,
        Power,
        Rabbit,
        RefreshCw,
        Rocket,
        RotateCcw,
        SearchX,
        Settings,
        Shapes,
        Shield,
        Shirt,
        Skull,
        SlidersHorizontal,
        Smartphone,
        Sofa,
        Sparkles,
        Spline,
        Store,
        Sun,
        Tablet,
        Tag,
        Trash,
        TreeDeciduous,
        TreePalm,
        TreePine,
        Triangle,
        TriangleAlert,
        Trophy,
        Tv,
        User,
        Users,
        Utensils,
        Volume,
        Volume1,
        Volume2,
        VolumeX,
        WifiOff,
        Wrench,
        X,
        Zap
    ]
);

/// The asset source the Portal registers.
pub struct PortalAssets;

impl AssetSource for PortalAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        match PageIcons.load(path)? {
            Some(data) => Ok(Some(data)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let mut names = PageIcons.list(path)?;
        names.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(names)
    }
}
