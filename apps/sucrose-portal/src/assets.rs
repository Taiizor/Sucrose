//! The Portal's asset source: the default component icons plus the Lucide icons the Portal's pages add. Only the added
//! icons are embedded, not the whole catalog.

use std::borrow::Cow;

use gpui_kit::{AssetSource, SharedString};

// Add the icon of a new page here (Lucide names as in `gpui_kit::assets::IconName`).
gpui_kit::assets::icon_assets!(
    PageIcons,
    [
        AppWindow,
        ArrowLeft,
        Baby,
        Ban,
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
        CircleX,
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
        Flag,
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
        Link,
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
        Pencil,
        PenTool,
        Pipette,
        Plus,
        Power,
        Rabbit,
        RefreshCw,
        Repeat,
        Rocket,
        RotateCcw,
        SearchX,
        Settings,
        Shapes,
        Shield,
        ShieldCheck,
        Share2,
        Shirt,
        Skull,
        SlidersHorizontal,
        Smartphone,
        Sofa,
        Sparkles,
        Spline,
        SquarePlay,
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
        Upload,
        User,
        Users,
        Utensils,
        Video,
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

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashMap};

    use gpui_kit::assets::IconName;

    use super::*;

    /// An icon that no asset source of the Portal embeds draws nothing and logs `could not find asset` (the Report
    /// Theme item's `Flag` in 05-33), so every `IconName` the Portal's sources name is loaded through `PortalAssets`.
    #[test]
    fn every_icon_the_portal_names_is_embedded() {
        let paths: HashMap<String, SharedString> = IconName::ALL
            .iter()
            .map(|icon| (format!("{icon:?}"), icon.path()))
            .collect();
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        crate::theme::tests::rust_files(&source, &mut files);
        assert!(files.len() > 20, "the scan found the Portal sources");
        let mut names = BTreeSet::new();
        let mut missing = Vec::new();
        for file in files {
            let relative = file
                .strip_prefix(&source)
                .expect("a found file lies under src")
                .to_string_lossy()
                .replace('\\', "/");
            if relative == "assets.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&file).expect("a source file reads");
            for (index, line) in text.lines().enumerate() {
                for (at, marker) in line.match_indices("IconName::") {
                    let rest = &line[at + marker.len()..];
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    if !name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                        continue;
                    }
                    let place = format!("{relative}:{}", index + 1);
                    names.insert(name.clone());
                    match paths.get(&name) {
                        None => missing.push(format!(
                            "{place}: IconName::{name} is not a variant of gpui_kit::assets::IconName"
                        )),
                        Some(path) => {
                            if !matches!(PortalAssets.load(path), Ok(Some(_))) {
                                missing.push(format!(
                                    "{place}: IconName::{name} -> {path} has no embedded asset (add {name} to PageIcons)"
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(names.len() > 50, "the scan found the icons the Portal names");
        assert!(
            missing.is_empty(),
            "icons the Portal names but does not embed (each would draw nothing and log could not find asset):\n{}",
            missing.join("\n")
        );
    }
}
