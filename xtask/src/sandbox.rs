//! The Windows Sandbox trials as generated files (SVC-03, SVC-04, TRAY-04, D-08): `cargo xtask sandbox --trial round-e --packages <dir>`,
//! the early lock screen trial of Round F (05-113): `cargo xtask sandbox --trial round-f-early --app <dir> --media <dir>`, and the
//! final one (05-121): `cargo xtask sandbox --trial round-f --packages <dir> --library <dir>` (the installed package, the Portal's own
//! dialog, eight lock steps and the records).
//!
//! The task writes `target/sandbox/round-e/` and opens nothing: `round-e.wsb` (the Sandbox configuration, with the absolute Windows
//! paths of this machine, so it is never committed), `payload/` (mapped read-only as `C:\Trial`: the C# package of the live release,
//! the Rust packages, the update trial packages with their fixture server layout, `tools\xtask.exe` and the step files in `steps\`)
//! and `out/` (mapped writable as `C:\Out`: every step writes what it did and read into `C:\Out\<step>\`, so a later run of the agent
//! can read the result). The maintainer opens the `.wsb` and double-clicks the step files inside the Sandbox, one after the other.
//!
//! The step files are text this module generates (`cmd` with PowerShell lines inside); nothing here runs one, on this machine or any
//! other: they install and uninstall the C# and the Rust app, set startup entries and edit the Sandbox user's settings, and are meant
//! for the Sandbox only. Their text is proven by unit tests that read it. `cargo xtask serve-update` (the fixture server of step 7),
//! `package --trial-update` and the `update-trial` feature of `sucrose` make the update trial possible without the real server.

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use sucrose_core::version::LegacyVersion;
use sucrose_update::{
    naming::{ArchToken, Extension, installer_name},
    release::parse_releases,
};

use crate::{fetch_engines, package, pe_imports, serve_update, target_dir, update_keys};

const USAGE: &str = "usage: cargo xtask sandbox --trial round-e --packages <dir> [--arch x64] [--rebuild]
       cargo xtask sandbox --trial round-f-early --app <dir> --media <dir>
       cargo xtask sandbox --trial round-f --packages <dir> --library <dir>";

/// The trial of Round E (the installer, the uninstaller, the update).
const TRIAL_NAME: &str = "round-e";

/// The early lock screen trial of Round F (05-113): the production DLL and helper in a Sandbox, six steps.
const EARLY_TRIAL_NAME: &str = "round-f-early";

/// The final lock screen trial of Round F (05-121): the installed package and the whole flow of 05-122, steps F1..F8.
const FINAL_TRIAL_NAME: &str = "round-f";

/// The release of the C# app the trials start from (the live x64 asset of this release).
const CLASSIC_RELEASE: &str = "26.11.22.0";

/// The release list the C# package is found in (a read).
const RELEASE_LIST_URL: &str = "https://sucrose.soferity.com/v8/Kernel/Release";

/// The most bytes of the release list that are read.
const RELEASE_LIST_CAP: u64 = 4 * 1024 * 1024;

/// The version of the first update trial package (N) and of the one the update finds (N+1).
const TRIAL_FROM: &str = "26.11.22.1";
const TRIAL_TO: &str = "26.11.22.2";

/// The address the update trial build reads from: `serve-update`'s default (`apps/sucrose/src/update.rs`).
const TRIAL_BASE: &str = concat!("http://127.0.0.1:", "8787");

/// What the Sandbox sees of the two mapped folders.
const SANDBOX_PAYLOAD: &str = r"C:\Trial";
const SANDBOX_OUT: &str = r"C:\Out";

/// The release list of the live server of 2026-12-15 (with the sizes), for the test of the C# asset choice.
#[cfg(test)]
const LIVE_LIST: &str = include_str!("../../crates/sucrose-update/tests/fixtures/release.json");

/// The C# package a trial starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ClassicAsset {
    name: String,
    url: String,
    size: u64,
}

/// The live x64 installer of [`CLASSIC_RELEASE`] in the release list `bytes`, with the size the list names.
fn classic_asset(bytes: &[u8]) -> Result<ClassicAsset, String> {
    let releases = parse_releases(bytes).map_err(|error| format!("the release list is not valid: {error}"))?;
    let tag = format!("v{CLASSIC_RELEASE}");
    let name = installer_name(ArchToken::X64, CLASSIC_RELEASE, Extension::Executable);
    let asset = releases
        .iter()
        .filter(|release| release.tag == tag)
        .flat_map(|release| release.assets.iter())
        .find(|asset| asset.name == name)
        .ok_or_else(|| format!("the release list has no {name} in {tag}"))?;
    Ok(ClassicAsset {
        name: asset.name.clone(),
        url: asset.url.clone(),
        size: asset.size,
    })
}

/// The package files of a Rust build found in a folder: the installer and the archive of x64 (required) and the installer of x86.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RustPackages {
    x64_exe: String,
    x64_7z: String,
    x86_exe: Option<String>,
    /// Every `Sucrose_Bundle_*` installer, archive and signature file found, with its path.
    files: Vec<(String, PathBuf)>,
}

/// Whether `name` is the installer of `arch` of some release, and which one.
fn release_of(name: &str, arch: ArchToken, extension: Extension) -> Option<LegacyVersion> {
    let prefix = installer_name(arch, "", extension);
    let stem = prefix.strip_suffix(extension.as_str())?;
    let text = name.strip_prefix(stem)?.strip_suffix(extension.as_str())?;
    LegacyVersion::from_four_parts(text).ok()
}

/// Every file below `folder`, however deep (a `gh run download` folder has one subfolder for each artifact).
fn files_under(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// How far a copy of a package file below `folder` can be trusted to be the signed release file: 0 for the artifacts named
/// `release-<arch>` (the release assets of the CI run), 1 for any other folder with "signed" in its name, 2 for the rest (the unsigned
/// stage artifacts `installer-<arch>` and `installers-unsigned` among them).
fn package_rank(folder: &Path, path: &Path) -> u8 {
    let below = path.strip_prefix(folder).unwrap_or(path);
    let parents: Vec<String> = below
        .parent()
        .map(|parent| {
            parent
                .components()
                .map(|part| part.as_os_str().to_string_lossy().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();
    if parents.iter().any(|part| part.starts_with("release-")) {
        0
    } else if parents
        .iter()
        .any(|part| part.contains("signed") && !part.contains("unsigned"))
    {
        1
    } else {
        2
    }
}

/// Reads the package files of `folder` and its subfolders.
fn find_rust_packages(folder: &Path) -> Result<RustPackages, String> {
    let mut all = Vec::new();
    files_under(folder, &mut all);
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for path in all {
        let Some(name) = path.file_name().and_then(|name| name.to_str()).map(str::to_owned) else {
            continue;
        };
        let wanted =
            name.starts_with("Sucrose_Bundle_") && [".exe", ".7z", ".sig"].iter().any(|end| name.ends_with(end));
        if !wanted {
            continue;
        }
        // The same name can sit in several artifacts (a CI download holds the unsigned stage installers beside the signed
        // release files): the most trusted copy is the one carried, the first of equal rank.
        match files.iter().position(|(known, _)| *known == name) {
            None => files.push((name, path)),
            Some(at) if package_rank(folder, &path) < package_rank(folder, &files[at].1) => files[at] = (name, path),
            Some(_) => {}
        }
    }
    let newest = |arch: ArchToken, extension: Extension| {
        files
            .iter()
            .filter_map(|(name, _)| release_of(name, arch, extension).map(|version| (version, name.clone())))
            .max_by_key(|(version, _)| *version)
    };
    let (version, x64_exe) = newest(ArchToken::X64, Extension::Executable)
        .ok_or_else(|| format!("no x64 installer (Sucrose_Bundle_*_x64_*.exe) in {}", folder.display()))?;
    let x64_7z = installer_name(ArchToken::X64, &version.to_string(), Extension::Compressed);
    if !files.iter().any(|(name, _)| *name == x64_7z) {
        return Err(format!(
            "the archive {x64_7z} is missing next to the x64 installer in {}",
            folder.display()
        ));
    }
    let x86_exe = newest(ArchToken::X86, Extension::Executable).map(|(_, name)| name);
    Ok(RustPackages {
        x64_exe,
        x64_7z,
        x86_exe,
        files,
    })
}

/// The names the step files refer to.
#[derive(Debug, Clone)]
struct Names {
    classic_exe: String,
    rust_exe: String,
    rust_7z: String,
    x86_exe: Option<String>,
    trial_from_exe: String,
}

/// A text of lines; the files are written with CRLF (cmd.exe needs it for labels).
#[derive(Default)]
struct Script(Vec<String>);

impl Script {
    fn line(&mut self, text: impl AsRef<str>) -> &mut Self {
        self.0.push(text.as_ref().to_owned());
        self
    }

    fn text(&self) -> String {
        let mut text = self.0.join("\n");
        text.push('\n');
        text
    }
}

/// The CRLF bytes of a script text.
fn crlf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

const PS_HEAD: &str = "powershell -NoProfile -ExecutionPolicy Bypass -Command";

/// A PowerShell line of a step file: the code sits in one pair of double quotes, so it holds none (it uses single quotes and
/// `[char]34`) and no percent sign (cmd would expand it).
fn ps(code: &str) -> String {
    assert!(
        !code.contains('"') && !code.contains('%'),
        "a PowerShell line holds no quote or percent: {code}"
    );
    format!("{PS_HEAD} \"{code}\"")
}

/// The call of `pin.cmd` that comes before anything starts.
const PIN_CALL: &str = r#"call "%~dp0pin.cmd""#;

/// Writes a Json file of the Sandbox user's `Sucrose\Setting` folder with a value set (UTF-8 without a byte order mark; a missing
/// or empty file starts as an empty object; every other key stays).
const WRITE_JSON: &str =
    "[IO.File]::WriteAllText($f, ($j | ConvertTo-Json -Depth 32), (New-Object Text.UTF8Encoding $false))";

/// Sets keys of the C# `Setting\<File>.json` files, which hold their values below a `Properties` object (docs/legacy/formats.md 1.1: a file
/// without it is reset to `{"Properties":{}}`, so keys at the root would pin nothing). `entries` is a PowerShell list of
/// `@('File.json','Key',value)`; a list of one entry starts with a comma (`,@(...)`), or PowerShell flattens it. Every other
/// key of a file stays.
fn csharp_set_code(entries: &str) -> String {
    format!(
        "$d=Join-Path $env:APPDATA 'Sucrose\\Setting'; New-Item -ItemType Directory -Force -Path $d | Out-Null; \
         foreach($e in @({entries})){{ \
         $f=Join-Path $d $e[0]; $j=$null; if(Test-Path $f){{ try {{ $j=Get-Content -Raw -Encoding UTF8 $f | ConvertFrom-Json }} catch {{ }} }}; \
         if(-not $j){{ $j=[pscustomobject]@{{}} }}; \
         if(-not $j.Properties){{ $j | Add-Member -NotePropertyName Properties -NotePropertyValue ([pscustomobject]@{{}}) -Force }}; \
         $j.Properties | Add-Member -NotePropertyName $e[1] -NotePropertyValue $e[2] -Force; {WRITE_JSON} }}"
    )
}

/// `pin.cmd`'s C# half: the four keys of the C# files that would send something to the real service, set to false.
fn csharp_pin_code() -> String {
    csharp_set_code(
        "@('General.json','TelemetryData',$false),@('General.json','ExceptionData',$false),@('Hook.json','DiscordConnect',$false),@('Update.json','Auto',$false)",
    )
}

/// Stops the Rust `sucrose-portal.exe` and then `sucrose.exe` of the Sandbox user's `App\` folder, found by their full path (never by
/// image name): the Portal first, because it starts a new service when its connection ends.
const STOP_RUST: &str = "$a=Join-Path $env:LOCALAPPDATA 'Sucrose\\App'; foreach($n in @('sucrose-portal.exe','sucrose.exe')){ $full=Join-Path $a $n; \
    Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -ieq $full) } | Stop-Process -Force -ErrorAction SilentlyContinue; \
    Start-Sleep -Seconds 2 }";

/// Sets values of `Sucrose.json` when the file exists: `entries` is a PowerShell list of `@('Section','Key',value)` (two at least).
fn rust_json_code(entries: &str) -> String {
    format!(
        "$f=Join-Path $env:APPDATA 'Sucrose\\Setting\\Sucrose.json'; if(Test-Path $f){{ $j=Get-Content -Raw -Encoding UTF8 $f | ConvertFrom-Json; \
         foreach($e in @({entries})){{ if(-not $j.($e[0])){{ $j | Add-Member -NotePropertyName $e[0] -NotePropertyValue ([pscustomobject]@{{}}) -Force }}; \
         $j.($e[0]) | Add-Member -NotePropertyName $e[1] -NotePropertyValue $e[2] -Force }}; {WRITE_JSON} }}"
    )
}

/// The text of `pin.cmd`: the keys that could make the app send something to the real service are false before anything starts.
fn pin_script() -> String {
    let mut s = Script::default();
    s.line("@echo off");
    s.line("rem Sets the keys that would send data to the real service to false (D-03): the C# files, then Sucrose.json of the Rust app.");
    s.line(ps(&csharp_pin_code()));
    s.line("rem The Rust service is the only writer of Sucrose.json while it runs: stop it by path first, the Portal before it.");
    s.line(ps(STOP_RUST));
    s.line(ps(&rust_json_code(
        "@('General','TelemetryData',$false),@('General','ExceptionData',$false),@('Hook','DiscordConnect',$false),@('Update','Auto',$false)",
    )));
    s.text()
}

/// The first lines of a step file.
fn header(n: &str, title: &str) -> Script {
    let mut s = Script::default();
    s.line("@echo off");
    s.line("setlocal");
    s.line(format!(
        "rem Step {n}: {title}. Generated by cargo xtask sandbox; meant for Windows Sandbox only."
    ));
    s.line(format!(r#"set "OUT={SANDBOX_OUT}\{n}""#));
    s.line(r#"if not exist "%OUT%" mkdir "%OUT%""#);
    s.line(format!("echo Step {n}: {title}"));
    s
}

/// The last lines: the done file, then the message and the pause that keep the window open.
fn finish(s: &mut Script, n: &str) {
    s.line(r#"(echo done& echo %DATE% %TIME%) > "%OUT%\done.txt""#);
    s.line(format!("echo Step {n} is finished. You can close this window."));
    s.line("pause");
}

/// Waits about `seconds` seconds (`timeout` does not work without a console input).
fn wait(s: &mut Script, seconds: u32) {
    s.line(format!("ping -n {} 127.0.0.1 >nul", seconds + 1));
}

/// Copies the Sandbox user's `Sucrose\Log\*.log` files into `%OUT%\Log\` and writes `copied.txt` with their names (or `no log folder`)
/// before `done.txt`; each step that reads a log carries these lines itself.
fn log_copy(s: &mut Script) {
    s.line(r#"mkdir "%OUT%\Log" 2>nul"#);
    s.line(r#"if not exist "%APPDATA%\Sucrose\Log\" goto :nolog@N@"#);
    s.line(r#"copy /y "%APPDATA%\Sucrose\Log\*.log" "%OUT%\Log\" >nul 2>&1"#);
    s.line(r#"dir /b "%OUT%\Log\*.log" > "%OUT%\copied.tmp" 2>nul"#);
    s.line(r#"move /y "%OUT%\copied.tmp" "%OUT%\Log\copied.txt" >nul"#);
    s.line("goto :logdone@N@");
    s.line(":nolog@N@");
    s.line(r#">"%OUT%\Log\copied.txt" echo no log folder"#);
    s.line(":logdone@N@");
}

/// What a record step writes: the folders, both task names, the Run values, the Userinit value, the shortcuts' targets, the Uninstall
/// entry, the consent keys, the GPU-preference values under the root, the running Sucrose processes and Sucrose.json.
fn record_lines(s: &mut Script) {
    s.line(r#"dir /b "%LOCALAPPDATA%\Sucrose" > "%OUT%\folders.txt" 2>&1"#);
    s.line(r#"dir /b "%LOCALAPPDATA%\Sucrose\App" > "%OUT%\app-folder.txt" 2>&1"#);
    s.line(r#"schtasks /Query /TN "\Sucrose\Autorun for Sucrose" /V /FO LIST > "%OUT%\task-csharp.txt" 2>&1"#);
    s.line(r#"schtasks /Query /TN "\Sucrose\Sucrose.Service" /V /FO LIST > "%OUT%\task-rust.txt" 2>&1"#);
    s.line(r#"reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" > "%OUT%\run.txt" 2>&1"#);
    s.line(r#"reg query "HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon" /v Userinit > "%OUT%\userinit.txt" 2>&1"#);
    s.line(ps(
        "$s=New-Object -ComObject WScript.Shell; $o='C:\\Out\\@N@\\shortcuts.txt'; Set-Content $o ''; \
         foreach($d in @([Environment]::GetFolderPath('Desktop'),[Environment]::GetFolderPath('Programs'))){ \
         Get-ChildItem -Path $d -Filter '*.lnk' -Recurse -ErrorAction SilentlyContinue | Where-Object { $_.Name -like '*Sucrose*' } | \
         foreach { Add-Content $o ($_.FullName+' -> '+$s.CreateShortcut($_.FullName).TargetPath) } }",
    ));
    s.line(r#"reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose" /s > "%OUT%\uninstall.txt" 2>&1"#);
    s.line(ps(
        "$f=Join-Path $env:APPDATA 'Sucrose\\Setting\\Sucrose.json'; $o='C:\\Out\\@N@\\consent.txt'; \
         if(Test-Path $f){ $j=Get-Content -Raw -Encoding UTF8 $f | ConvertFrom-Json; \
         Set-Content $o ('ConsentAnswered='+$j.General.ConsentAnswered+' TelemetryData='+$j.General.TelemetryData+' ExceptionData='+$j.General.ExceptionData+\
         ' DiscordConnect='+$j.Hook.DiscordConnect+' UpdateAuto='+$j.Update.Auto) } else { Set-Content $o 'no Sucrose.json' }",
    ));
    s.line(ps(
        "$k='HKCU:\\Software\\Microsoft\\DirectX\\UserGpuPreferences'; $o='C:\\Out\\@N@\\gpu.txt'; Set-Content $o ''; \
         if(Test-Path $k){ $p=Get-ItemProperty $k; foreach($n in $p.PSObject.Properties){ if($n.Name -like '*Sucrose*'){ Add-Content $o ($n.Name+' = '+$n.Value) } } }",
    ));
    s.line(ps(
        "Get-Process | Where-Object { $_.Name -like 'sucrose*' } | Select-Object Name,Id,Path | Format-List | Out-String | Set-Content 'C:\\Out\\@N@\\processes.txt'",
    ));
    s.line(r#"type "%APPDATA%\Sucrose\Setting\Sucrose.json" > "%OUT%\sucrose-json.txt" 2>&1"#);
}

/// Starts the sampler that writes `measure.csv` every 500 ms: the installer process (its id in `installer.pid`) and every
/// `sucrose*` process, with the working set, the private bytes and the CPU time.
fn sampler_start(s: &mut Script) {
    s.line(r#"del "%OUT%\sampler.stop" 2>nul"#);
    s.line(format!(
        "start \"\" /min {PS_HEAD} \"{}\"",
        "$o='C:\\Out\\@N@\\measure.csv'; Set-Content $o 'time,pid,name,working_set,private_bytes,cpu_seconds'; \
         while(-not (Test-Path 'C:\\Out\\@N@\\sampler.stop')){ $ip=0; if(Test-Path 'C:\\Out\\@N@\\installer.pid'){ $ip=[int](Get-Content 'C:\\Out\\@N@\\installer.pid') }; \
         $t=Get-Date -Format o; foreach($p in @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'sucrose*' -or $_.Id -eq $ip })){ \
         try { Add-Content $o ('{0},{1},{2},{3},{4},{5}' -f $t,$p.Id,$p.Name,$p.WorkingSet64,$p.PrivateMemorySize64,[math]::Round($p.TotalProcessorTime.TotalSeconds,3)) } catch { } }; \
         Start-Sleep -Milliseconds 500 }"
    ));
}

fn sampler_stop(s: &mut Script) {
    s.line(r#">"%OUT%\sampler.stop" echo stop"#);
    wait(s, 3);
}

/// The check of the 7-byte archive magic of the C# updater's `CheckArchive` on `archive` (a file name inside `Cache\Bundle`): exit 0
/// when it is a 7z archive, 1 when not.
fn magic_code(archive: &str) -> String {
    format!(
        "$f=Join-Path $env:APPDATA 'Sucrose\\Cache\\Bundle\\{archive}'; $s=[IO.File]::OpenRead($f); $b=New-Object byte[] 7; $null=$s.Read($b,0,7); $s.Close(); \
         $h=-join ($b | foreach {{ $_.ToString('x2') }}); Set-Content 'C:\\Out\\@N@\\magic.txt' $h; if($h -eq '377abcaf271c00'){{ exit 0 }} else {{ exit 1 }}"
    )
}

/// The C# updater's way to a package that is an archive: the archive goes into `%AppData%\Sucrose\Cache\Bundle`, its magic is
/// checked, the `.exe` named after it is extracted with `tar`. The next line starts that `.exe`.
fn bundle_extract(s: &mut Script, archive: &str, clear: bool) {
    s.line(r#"set "BUNDLE=%APPDATA%\Sucrose\Cache\Bundle""#);
    s.line(r#"if not exist "%BUNDLE%" mkdir "%BUNDLE%""#);
    if clear {
        s.line("rem The updater's StepCache: the files of the bundle folder are deleted first.");
        s.line(r#"del /q "%BUNDLE%\*" 2>nul"#);
    }
    s.line(format!(
        r#"copy /y "{SANDBOX_PAYLOAD}\rust\{archive}" "%BUNDLE%\{archive}" >nul"#
    ));
    s.line(ps(&magic_code(archive)));
    s.line("if errorlevel 1 goto :badmagic@N@");
    s.line(format!(r#"tar -xf "%BUNDLE%\{archive}" -C "%BUNDLE%""#));
}

/// The end of a step whose archive did not have the 7z magic.
fn bad_magic_end(s: &mut Script) {
    s.line("goto :end@N@");
    s.line(":badmagic@N@");
    s.line("echo The archive does not start with the 7z magic: nothing was run.");
    s.line(r#">"%OUT%\exitcode.txt" echo not run: bad magic"#);
    s.line(":end@N@");
}

/// The steps, as (file name, text). Every text had its `@N@` replaced by the step number.
fn steps(names: &Names) -> Vec<(String, String)> {
    let classic = format!(r#"start /wait "" "{SANDBOX_PAYLOAD}\classic\{}" /s"#, names.classic_exe);
    let rust = &names.rust_exe;
    let archive = &names.rust_7z;
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |file: &str, n: &str, script: Script| {
        out.push((file.to_owned(), script.text().replace("@N@", n)));
    };

    // 1: the C# app, silently, with the Scheduler startup.
    let mut s = header("1", "install the C# app silently and give it the Scheduler startup");
    s.line(PIN_CALL);
    s.line(&classic);
    s.line(r#">"%OUT%\install-exitcode.txt" echo %ERRORLEVEL%"#);
    s.line("rem The Scheduler startup as the C# Portal writes it: the task of the Launcher and RunStartup 3 in General.json.");
    s.line(ps(
        "$a=Join-Path $env:LOCALAPPDATA 'Sucrose\\Sucrose.Launcher\\Sucrose.Launcher.exe'; $x=New-ScheduledTaskAction -Execute $a; \
         $t=New-ScheduledTaskTrigger -AtLogOn -User ([Security.Principal.WindowsIdentity]::GetCurrent().Name); \
         $e=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero); \
         Register-ScheduledTask -TaskPath '\\Sucrose\\' -TaskName 'Autorun for Sucrose' -Action $x -Trigger $t -Settings $e -Description 'Sucrose Wallpaper Engine' -Force *> 'C:\\Out\\@N@\\task-create.txt'",
    ));
    s.line(r#"schtasks /Query /TN "\Sucrose\Autorun for Sucrose" /V /FO LIST > "%OUT%\task-created.txt" 2>&1"#);
    s.line(ps(&csharp_set_code(",@('General.json','RunStartup',3)")));
    s.line(ps(
        "if(-not (Get-Process -Name 'Sucrose.Launcher' -ErrorAction SilentlyContinue)){ Start-Process -FilePath (Join-Path $env:LOCALAPPDATA 'Sucrose\\Sucrose.Launcher\\Sucrose.Launcher.exe') }",
    ));
    wait(&mut s, 20);
    s.line(ps("Get-Process | Where-Object { $_.Name -like 'sucrose*' } | Select-Object Name,Id,Path | Format-List | Out-String | Set-Content 'C:\\Out\\@N@\\processes.txt'"));
    finish(&mut s, "1");
    add("1-classic.cmd", "1", s);

    // 2: the Rust installer the way the C# updater's CompleteSilent branch runs a package.
    let mut s = header(
        "2",
        "run the Rust installer like the C# updater (archive, magic, tar, silent)",
    );
    s.line(PIN_CALL);
    bundle_extract(&mut s, archive, false);
    s.line(format!(r#"start /wait "" "%BUNDLE%\{rust}" /s"#));
    s.line(r#">"%OUT%\exitcode.txt" echo %ERRORLEVEL%"#);
    bad_magic_end(&mut s);
    wait(&mut s, 20);
    finish(&mut s, "2");
    add("2-like-classic-updater.cmd", "2", s);

    // 3, 6, 10: records.
    for (n, file, title) in [
        (
            "3",
            "3-record.cmd",
            "record the state after the Rust install over the C# app",
        ),
        ("6", "6-record.cmd", "record the state after the windowed install"),
        (
            "10",
            "10-record.cmd",
            "record the state after the silent install and the quiet uninstall",
        ),
    ] {
        let mut s = header(n, title);
        record_lines(&mut s);
        log_copy(&mut s);
        finish(&mut s, n);
        add(file, n, s);
    }

    // 4: back to C#.
    let mut s = header("4", "put the C# app back silently (going back to C#)");
    s.line(PIN_CALL);
    s.line(&classic);
    s.line(r#">"%OUT%\install-exitcode.txt" echo %ERRORLEVEL%"#);
    wait(&mut s, 15);
    s.line(ps("Get-Process | Where-Object { $_.Name -like 'sucrose*' } | Select-Object Name,Id,Path | Format-List | Out-String | Set-Content 'C:\\Out\\@N@\\processes.txt'"));
    finish(&mut s, "4");
    add("4-classic-again.cmd", "4", s);

    // 5: the windowed install, as the C# updater starts every mode but CompleteSilent.
    let mut s = header("5", "run the Rust installer windowed like the C# updater");
    s.line(PIN_CALL);
    s.line("rem Settings without a consent answer, as a C# user's first run of the new installer meets them (05-88): stop the Rust processes");
    s.line("rem by path, the Portal first (D-032), then clear General.ConsentAnswered and write what the file says to consent-before.txt.");
    s.line(ps(STOP_RUST));
    s.line(ps(&format!(
        "$f=Join-Path $env:APPDATA 'Sucrose\\Setting\\Sucrose.json'; $o='C:\\Out\\@N@\\consent-before.txt'; \
         if(Test-Path $f){{ $j=Get-Content -Raw -Encoding UTF8 $f | ConvertFrom-Json; \
         $j.General | Add-Member -NotePropertyName ConsentAnswered -NotePropertyValue $false -Force; {WRITE_JSON}; \
         $r=(Get-Content -Raw -Encoding UTF8 $f | ConvertFrom-Json).General.ConsentAnswered; Set-Content $o ('ConsentAnswered='+$r) }} else {{ Set-Content $o 'no Sucrose.json' }}"
    )));
    s.line(r#"type "%OUT%\consent-before.txt""#);
    s.line("echo.");
    s.line("echo In the installer window switch BOTH choices off on the consent page:");
    s.line("echo Automatic Error Reporting and Share Usage Statistics. Then finish the installation.");
    s.line("echo.");
    bundle_extract(&mut s, archive, true);
    sampler_start(&mut s);
    s.line(ps(&format!(
        "$p=Start-Process -FilePath (Join-Path $env:APPDATA 'Sucrose\\Cache\\Bundle\\{rust}') -PassThru; Set-Content 'C:\\Out\\@N@\\installer.pid' $p.Id; \
         $p.WaitForExit(); Set-Content 'C:\\Out\\@N@\\installer-exit.txt' $p.ExitCode"
    )));
    sampler_stop(&mut s);
    bad_magic_end(&mut s);
    finish(&mut s, "5");
    add("5-install-window.cmd", "5", s);

    // 7: the update trial.
    let mut s = header(
        "7",
        "the update trial: install package N, serve N+1 locally and wait for the update",
    );
    s.line(PIN_CALL);
    s.line(ps(STOP_RUST));
    s.line(ps(&rust_json_code(
        "@('Update','Auto',$false),@('Update','LimitValue',20),@('Update','LimitType','Megabyte'),@('General','TelemetryData',$false)",
    )));
    sampler_start(&mut s);
    s.line(format!(
        r#"start /wait "" "{SANDBOX_PAYLOAD}\trial\from\{}" -s"#,
        names.trial_from_exe
    ));
    s.line(r#">"%OUT%\install-exitcode.txt" echo %ERRORLEVEL%"#);
    s.line(format!(
        r#"start "serve-update" "{SANDBOX_PAYLOAD}\tools\xtask.exe" serve-update --root {SANDBOX_PAYLOAD}\trial --port 8787"#
    ));
    s.line("echo.");
    s.line(format!(
        "echo The update server runs on {TRIAL_BASE} and offers release {TRIAL_TO}; package {TRIAL_FROM} is installed."
    ));
    s.line("echo Now open the Sucrose tray menu and choose Check for Updates (or the Portal: Settings, Other, About, Check for Updates).");
    s.line("echo This step waits by itself until the update is installed (at most 15 minutes).");
    s.line("echo.");
    s.line(ps(&format!(
        "$d=Get-Date; $f=Join-Path $env:LOCALAPPDATA 'Sucrose\\App\\files.json'; $a=Join-Path $env:LOCALAPPDATA 'Sucrose\\App\\sucrose.exe'; \
         while(((Get-Date)-$d).TotalMinutes -lt 15){{ if(Test-Path $f){{ $v=$null; try {{ $v=(Get-Content -Raw -Encoding UTF8 $f | ConvertFrom-Json).version }} catch {{ }}; \
         if($v -eq '{TRIAL_TO}' -and (@(Get-Process -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -and ($_.Path -ieq $a) }}).Count -gt 0)){{ exit 0 }} }}; \
         Start-Sleep -Seconds 2 }}; exit 1"
    )));
    s.line(r#"if errorlevel 1 (set "SEEN=0") else (set "SEEN=1")"#);
    s.line("if \"%SEEN%\"==\"1\" ping -n 16 127.0.0.1 >nul");
    sampler_stop(&mut s);
    s.line(r#"copy /y "%LOCALAPPDATA%\Sucrose\App\files.json" "%OUT%\files.json" >nul 2>&1"#);
    log_copy(&mut s);
    s.line(r#"if "%SEEN%"=="1" goto :seen@N@"#);
    s.line(r#">"%OUT%\done.txt" echo update not seen within 15 minutes"#);
    s.line("goto :after@N@");
    s.line(":seen@N@");
    s.line(r#"(echo done& echo %DATE% %TIME%) > "%OUT%\done.txt""#);
    s.line(":after@N@");
    s.line("echo Step 7 is finished. You can close this window.");
    s.line("pause");
    add("7-update-trial.cmd", "7", s);

    // 8: windowed uninstall.
    let mut s = header("8", "uninstall windowed (the Uninstall entry's UninstallString)");
    s.line(PIN_CALL);
    s.line("echo Follow the uninstaller window; answer the questions as a user would.");
    s.line(ps(&uninstall_code("UninstallString", "8")));
    finish(&mut s, "8");
    add("8-uninstall-window.cmd", "8", s);

    // 9: silent install, quiet uninstall.
    let mut s = header("9", "install silently, then uninstall quietly (QuietUninstallString)");
    s.line(PIN_CALL);
    s.line(format!(r#"start /wait "" "{SANDBOX_PAYLOAD}\rust\{rust}" -s"#));
    s.line(r#">"%OUT%\install-exitcode.txt" echo %ERRORLEVEL%"#);
    wait(&mut s, 20);
    s.line(r#"reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose" /s > "%OUT%\uninstall-entry.txt" 2>&1"#);
    s.line(ps(&uninstall_code("QuietUninstallString", "9")));
    s.line(r#"reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose" > "%OUT%\uninstall-entry-after.txt" 2>&1"#);
    finish(&mut s, "9");
    add("9-silent-and-quiet.cmd", "9", s);

    // 11: x86.
    let mut s = header("11", "install the x86 package silently (WOW64 on the x64 Sandbox)");
    match &names.x86_exe {
        Some(x86) => {
            s.line(PIN_CALL);
            s.line(format!(r#"start /wait "" "{SANDBOX_PAYLOAD}\rust\{x86}" -s"#));
            s.line(r#">"%OUT%\install-exitcode.txt" echo %ERRORLEVEL%"#);
            wait(&mut s, 20);
            s.line(ps(
                "$a=Join-Path $env:LOCALAPPDATA 'Sucrose\\App\\sucrose.exe'; $o='C:\\Out\\@N@\\x86.txt'; \
                 if(Test-Path $a){ $b=[byte[]]([IO.File]::ReadAllBytes($a)[0..4095]); $pe=[BitConverter]::ToInt32($b,60); $m=[BitConverter]::ToUInt16($b,$pe+4); \
                 $n=@(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -ieq $a) }).Count; \
                 Set-Content $o (('machine=0x{0:x4} running=' -f $m)+$n) } else { Set-Content $o 'no App\\sucrose.exe' }",
            ));
            finish(&mut s, "11");
        }
        None => {
            s.line(r#">"%OUT%\done.txt" echo no x86 package in the payload"#);
            s.line("echo There is no x86 package in the payload: nothing to install.");
            s.line("pause");
        }
    }
    add("11-x86.cmd", "11", s);

    out
}

/// Runs the uninstaller named by the `value` of the Uninstall entry (a quoted path and arguments) and writes its exit code.
fn uninstall_code(value: &str, n: &str) -> String {
    format!(
        "$k='HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Sucrose'; $u=(Get-ItemProperty -Path $k -ErrorAction SilentlyContinue).{value}; \
         if(-not $u){{ Set-Content 'C:\\Out\\{n}\\uninstall-exitcode.txt' 'no {value}'; exit 1 }}; $q=[char]34; \
         if($u.StartsWith($q)){{ $i=$u.IndexOf($q,1); $exe=$u.Substring(1,$i-1); $a=$u.Substring($i+1).Trim() }} \
         else {{ $parts=$u.Split(' ',2); $exe=$parts[0]; $a=''; if($parts.Length -gt 1){{ $a=$parts[1] }} }}; \
         if($a){{ $p=Start-Process -FilePath $exe -ArgumentList $a -PassThru -Wait }} else {{ $p=Start-Process -FilePath $exe -PassThru -Wait }}; \
         Set-Content 'C:\\Out\\{n}\\uninstall-exitcode.txt' $p.ExitCode; \
         Start-Sleep -Seconds 3; $w=0; while($w -lt 600 -and @(Get-Process -ErrorAction SilentlyContinue | Where-Object {{ $_.Name -like 'Sucrose-Uninstall-*' }}).Count -gt 0){{ Start-Sleep -Seconds 1; $w++ }}; \
         Set-Content 'C:\\Out\\{n}\\uninstall-copy-waited.txt' $w"
    )
}

/// `logon.cmd`: at every sign-in of the Sandbox user it waits 60 s, then appends the time, the boot time and the `tasklist /v` lines of
/// `sucrose.exe` and `sucrose-portal.exe` with their image paths to `C:\Out\logon.txt` (the sign-in start of TRAY-04).
fn logon_script() -> String {
    let mut s = Script::default();
    s.line("@echo off");
    s.line("rem Runs at every sign-in of the Sandbox (a restart from inside the Sandbox keeps its data since Windows 11 22H2).");
    s.line(format!(r#"if not exist "{SANDBOX_OUT}" mkdir "{SANDBOX_OUT}""#));
    s.line("ping -n 61 127.0.0.1 >nul");
    s.line(format!(r#">>"{SANDBOX_OUT}\logon.txt" echo ---- %DATE% %TIME%"#));
    s.line(ps(&format!(
        "'boot '+(Get-CimInstance Win32_OperatingSystem).LastBootUpTime | Add-Content '{SANDBOX_OUT}\\logon.txt'"
    )));
    s.line(format!(
        r#"tasklist /v /fi "imagename eq sucrose.exe" >> "{SANDBOX_OUT}\logon.txt" 2>&1"#
    ));
    s.line(format!(
        r#"tasklist /v /fi "imagename eq sucrose-portal.exe" >> "{SANDBOX_OUT}\logon.txt" 2>&1"#
    ));
    s.line(ps(&format!(
        "Get-Process | Where-Object {{ $_.Name -like 'sucrose*' }} | Select-Object Name,Id,Path | Format-List | Out-String | Add-Content '{SANDBOX_OUT}\\logon.txt'"
    )));
    s.text()
}

/// The text of the `.wsb` file for the two folders on this machine.
fn wsb(payload: &str, out: &str) -> String {
    let escape = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<Configuration>\n  <VGpu>Default</VGpu>\n  <Networking>Enable</Networking>\n  <MappedFolders>\n    <MappedFolder>\n      \
         <HostFolder>{}</HostFolder>\n      <SandboxFolder>{SANDBOX_PAYLOAD}</SandboxFolder>\n      <ReadOnly>true</ReadOnly>\n    </MappedFolder>\n    \
         <MappedFolder>\n      <HostFolder>{}</HostFolder>\n      <SandboxFolder>{SANDBOX_OUT}</SandboxFolder>\n      <ReadOnly>false</ReadOnly>\n    </MappedFolder>\n  \
         </MappedFolders>\n  <LogonCommand>\n    <Command>{SANDBOX_PAYLOAD}\\steps\\logon.cmd</Command>\n  </LogonCommand>\n</Configuration>\n",
        escape(payload),
        escape(out)
    )
}

/// Every file of the `steps` folder as (name, text): `logon.cmd`, `pin.cmd` and the eleven steps.
fn all_scripts(names: &Names) -> Vec<(String, String)> {
    let mut files = vec![
        ("logon.cmd".to_owned(), logon_script()),
        ("pin.cmd".to_owned(), pin_script()),
    ];
    files.extend(steps(names));
    files
}

/// A file placed in the payload: a hard link where the volume allows it (the packages are large), else a copy.
fn place(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let _ = fs::remove_file(to);
    if fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|error| format!("cannot copy {} to {}: {error}", from.display(), to.display()))
}

/// The C# package in `cache`: the file of the live release list, downloaded once and kept (a read; the size the list names is the
/// check).
fn ensure_classic(cache: &Path) -> Result<(PathBuf, ClassicAsset), String> {
    let client = sucrose_http::Client::new(None);
    let list = client
        .get_bytes(RELEASE_LIST_URL, RELEASE_LIST_CAP)
        .map_err(|error| format!("cannot read the release list: {error}"))?;
    let asset = classic_asset(&list)?;
    fs::create_dir_all(cache).map_err(|error| format!("cannot create {}: {error}", cache.display()))?;
    let file = cache.join(&asset.name);
    if fs::metadata(&file).map(|meta| meta.len()).ok() == Some(asset.size) {
        println!("the C# package is cached: {} ({} bytes)", file.display(), asset.size);
    } else {
        fetch_engines::download(&asset.url, asset.size, &file)?;
    }
    Ok((file, asset))
}

/// Which trial to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trial {
    /// [`TRIAL_NAME`].
    RoundE,
    /// [`EARLY_TRIAL_NAME`].
    RoundFEarly,
    /// [`FINAL_TRIAL_NAME`].
    RoundF,
}

#[derive(Debug)]
struct Options {
    trial: Trial,
    /// The folder of the Rust packages of the Round E trial (empty for the early trial).
    packages: PathBuf,
    rebuild: bool,
    /// The folder with `sucrose-elevate.exe`, `sucrose_lockscreen.dll` and `xtask.exe` of the early trial (empty for Round E).
    app: PathBuf,
    /// The folder with the three media of the early trial (empty for Round E).
    media: PathBuf,
    /// The scratch data folder of the final trial (`Setting/` and `Library/`; empty for the others).
    library: PathBuf,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut trial: Option<String> = None;
    let mut packages: Option<PathBuf> = None;
    let mut app: Option<PathBuf> = None;
    let mut media: Option<PathBuf> = None;
    let mut library: Option<PathBuf> = None;
    let mut rebuild = false;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let mut value = |name: &str| rest.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match flag.as_str() {
            "--trial" => trial = Some(value("--trial")?),
            "--packages" => packages = Some(PathBuf::from(value("--packages")?)),
            "--app" => app = Some(PathBuf::from(value("--app")?)),
            "--media" => media = Some(PathBuf::from(value("--media")?)),
            "--library" => library = Some(PathBuf::from(value("--library")?)),
            "--arch" => {
                if value("--arch")? != "x64" {
                    return Err("the trial runs on the x64 Sandbox: --arch x64 is the only value".to_owned());
                }
            }
            "--rebuild" => rebuild = true,
            other => return Err(format!("unknown argument '{other}'\n{USAGE}")),
        }
    }
    match trial.as_deref() {
        Some(TRIAL_NAME) => {
            if app.is_some() || media.is_some() || library.is_some() {
                return Err(format!(
                    "--app and --media belong to --trial {EARLY_TRIAL_NAME}, --library to --trial {FINAL_TRIAL_NAME}\n{USAGE}"
                ));
            }
            let packages = packages.ok_or_else(|| format!("--packages <dir> is required\n{USAGE}"))?;
            Ok(Options {
                trial: Trial::RoundE,
                packages,
                rebuild,
                app: PathBuf::new(),
                media: PathBuf::new(),
                library: PathBuf::new(),
            })
        }
        Some(EARLY_TRIAL_NAME) => {
            if packages.is_some() || rebuild || library.is_some() {
                return Err(format!(
                    "--packages and --rebuild belong to --trial {TRIAL_NAME}, --library to --trial {FINAL_TRIAL_NAME}\n{USAGE}"
                ));
            }
            let app = app.ok_or_else(|| format!("--app <dir> is required\n{USAGE}"))?;
            let media = media.ok_or_else(|| format!("--media <dir> is required\n{USAGE}"))?;
            Ok(Options {
                trial: Trial::RoundFEarly,
                packages: PathBuf::new(),
                rebuild,
                app,
                media,
                library: PathBuf::new(),
            })
        }
        Some(FINAL_TRIAL_NAME) => {
            if app.is_some() || media.is_some() || rebuild {
                return Err(format!(
                    "--app and --media belong to --trial {EARLY_TRIAL_NAME}, --rebuild to --trial {TRIAL_NAME}\n{USAGE}"
                ));
            }
            let packages = packages.ok_or_else(|| format!("--packages <dir> is required\n{USAGE}"))?;
            let library = library.ok_or_else(|| format!("--library <dir> is required\n{USAGE}"))?;
            Ok(Options {
                trial: Trial::RoundF,
                packages,
                rebuild,
                app: PathBuf::new(),
                media: PathBuf::new(),
                library,
            })
        }
        _ => Err(format!(
            "--trial {TRIAL_NAME}, --trial {EARLY_TRIAL_NAME} or --trial {FINAL_TRIAL_NAME} is required\n{USAGE}"
        )),
    }
}

/// Builds (or reuses) the trial package of `version` under `build` and returns its installer and archive.
fn trial_package(version: &str, build: &Path, rebuild: bool) -> Result<(PathBuf, PathBuf), String> {
    let folder = build.join(version);
    let (installer, archive, _) = package::package_names_of_trial(version);
    let (installer, archive) = (
        folder.join("x86_64").join(installer),
        folder.join("x86_64").join(archive),
    );
    if !rebuild && installer.is_file() && archive.is_file() {
        println!("trial package {version} is reused: {}", installer.display());
        return Ok((installer, archive));
    }
    package::build_trial_package(version, &folder)
}

/// Writes the whole Sandbox folder.
fn generate(options: &Options) -> Result<(), String> {
    let target = target_dir();
    let root = target.join("sandbox").join(TRIAL_NAME);
    let cache = target.join("sandbox").join("cache");
    // The trial packages take long to build and are not the payload: they stay when the folder of the trial is written again.
    let builds = target.join("sandbox").join("trial-build");
    let payload = root.join("payload");
    let out = root.join("out");

    let rust = find_rust_packages(&options.packages)?;
    let (classic_file, classic) = ensure_classic(&cache)?;
    let (from_exe, _) = trial_package(TRIAL_FROM, &builds, options.rebuild)?;
    let (to_exe, to_7z) = trial_package(TRIAL_TO, &builds, options.rebuild)?;
    let signature = update_keys::sign_with_test_key(TRIAL_TO, &[to_exe.clone(), to_7z.clone()])?;

    if payload.exists() {
        fs::remove_dir_all(&payload).map_err(|error| format!("cannot clear {}: {error}", payload.display()))?;
    }
    fs::create_dir_all(&out).map_err(|error| format!("cannot create {}: {error}", out.display()))?;
    place(&classic_file, &payload.join("classic").join(&classic.name))?;
    for (name, path) in &rust.files {
        place(path, &payload.join("rust").join(name))?;
        println!("rust package {name} <- {}", path.display());
    }
    let name_of = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let from_name = name_of(&from_exe);
    place(&from_exe, &payload.join("trial").join("from").join(&from_name))?;
    let tag = format!("v{TRIAL_TO}");
    let served = payload.join("trial").join("Release").join(&tag);
    let sig_path = to_exe.with_file_name(&signature);
    let mut listed = Vec::new();
    for path in [&to_exe, &to_7z, &sig_path] {
        let name = name_of(path);
        place(path, &served.join(&name))?;
        let size = fs::metadata(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?
            .len();
        listed.push((name, size));
    }
    fs::write(
        payload.join("trial").join("release.json"),
        serve_update::release_json(TRIAL_BASE, &tag, &listed),
    )
    .map_err(|error| format!("cannot write release.json: {error}"))?;
    let exe = std::env::current_exe().map_err(|error| format!("cannot find xtask itself: {error}"))?;
    place(&exe, &payload.join("tools").join("xtask.exe"))?;

    let names = Names {
        classic_exe: classic.name,
        rust_exe: rust.x64_exe,
        rust_7z: rust.x64_7z,
        x86_exe: rust.x86_exe,
        trial_from_exe: from_name,
    };
    if names.x86_exe.is_none() {
        println!("no x86 package: step 11 will say so");
    }
    let steps_dir = payload.join("steps");
    fs::create_dir_all(&steps_dir).map_err(|error| format!("cannot create {}: {error}", steps_dir.display()))?;
    for (file, text) in all_scripts(&names) {
        fs::write(steps_dir.join(&file), crlf(&text)).map_err(|error| format!("cannot write {file}: {error}"))?;
    }
    let host = |path: &Path| -> Result<String, String> {
        let absolute =
            std::path::absolute(path).map_err(|error| format!("cannot resolve {}: {error}", path.display()))?;
        Ok(absolute.display().to_string().trim_start_matches(r"\\?\").to_owned())
    };
    let file = root.join("round-e.wsb");
    fs::write(&file, wsb(&host(&payload)?, &host(&out)?))
        .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    println!("wrote {}", file.display());
    println!(
        "nothing was started: open the .wsb yourself, then double-click the step files in C:\\Trial\\steps one after the other"
    );
    Ok(())
}

/// `cargo xtask sandbox --trial round-e --packages <dir> [--arch x64] [--rebuild]` or
/// `cargo xtask sandbox --trial round-f-early --app <dir> --media <dir>` or
/// `cargo xtask sandbox --trial round-f --packages <dir> --library <dir>`.
pub fn run(args: &[String]) -> ExitCode {
    let options = match parse_args(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    if !cfg!(windows) {
        eprintln!("sandbox runs on Windows only");
        return ExitCode::FAILURE;
    }
    let written = match options.trial {
        Trial::RoundE => generate(&options),
        Trial::RoundFEarly => generate_early(
            &options.app,
            &options.media,
            &target_dir().join("sandbox").join(EARLY_TRIAL_NAME),
        ),
        Trial::RoundF => std::env::current_exe()
            .map_err(|error| format!("cannot find xtask itself: {error}"))
            .and_then(|xtask| {
                generate_final(
                    &options.packages,
                    &options.library,
                    &xtask,
                    &target_dir().join("sandbox").join(FINAL_TRIAL_NAME),
                )
            }),
    };
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("failed: {message}");
            ExitCode::FAILURE
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The early lock screen trial of Round F (05-113).

/// The folder of the whole install of the lock screen inside the Sandbox, and the files its steps copy out.
const EARLY_FOLDER: &str = r"C:\Program Files\Sucrose\LockScreen";
const EARLY_LOG: &str = r"C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log";

/// The password the first step gives the Sandbox user, so the maintainer can unlock the Sandbox ([ASSUMED] text; the Sandbox is
/// thrown away when it closes).
const EARLY_PASSWORD: &str = "Sucrose-F1!";

/// The user the password is set for.
const EARLY_USER: &str = "WDAGUtilityAccount";

/// The class id of the production credential provider (the same text as `sucrose_core::lock_screen`'s CLSID).
const EARLY_CLSID: &str = "{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}";

/// The lock, the way the S1 run did it (05-ROUND-F-S1-RECORD.md).
const LOCK_LINE: &str = "rundll32.exe user32.dll,LockWorkStation";

/// The development client inside the Sandbox, and the helper it runs.
const EARLY_XTASK: &str = r"C:\Trial\tools\xtask.exe";
const EARLY_HELPER: &str = r"C:\Trial\app\sucrose-elevate.exe";

/// The files the app folder (`--app`) holds, and what the payload calls them (`app` and `tools`).
const EARLY_APP_FILES: [(&str, &str); 3] = [
    ("sucrose-elevate.exe", "app"),
    ("sucrose_lockscreen.dll", "app"),
    ("xtask.exe", "tools"),
];

/// The three media of the media folder (`--media`): the H.264 video, the tone video with sound and the animated GIF.
const EARLY_MEDIA: [&str; 3] = ["h264.mp4", "tone.avi", "anim.gif"];

/// The sampler of the whole trial: every process named LogonUI or sucrose* every 500 ms into `C:\Out\sampler.csv`, until step 6
/// writes `C:\Out\sampler.stop`. The CPU time is read apart, so a process whose times are not readable still gets its memory row, and
/// it is written with the invariant culture (the Turkish Sandbox would write a decimal comma and split the CSV row, 05-114).
const TRIAL_SAMPLER: &str = concat!(
    r"$o='C:\Out\sampler.csv'; Set-Content $o 'time,pid,name,working_set,private_bytes,cpu_seconds'; ",
    r"while(-not (Test-Path 'C:\Out\sampler.stop')){ $t=Get-Date -Format o; ",
    r"foreach($p in @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Name -eq 'LogonUI' -or $_.Name -like 'sucrose*' })){ ",
    r"$c=''; try { $c=[math]::Round($p.TotalProcessorTime.TotalSeconds,3).ToString([Globalization.CultureInfo]::InvariantCulture) } catch { }; ",
    r"Add-Content $o ('{0},{1},{2},{3},{4},{5}' -f $t,$p.Id,$p.Name,$p.WorkingSet64,$p.PrivateMemorySize64,$c) }; ",
    r"Start-Sleep -Milliseconds 500 }"
);

/// Starts the trial's one sampler (a minimized PowerShell that outlives the lock).
fn trial_sampler_start(s: &mut Script) {
    s.line(r#"del "C:\Out\sampler.stop" 2>nul"#);
    s.line(format!("start \"\" /min {PS_HEAD} \"{}\"", TRIAL_SAMPLER));
}

/// Asks the sampler to stop and gives it three seconds.
fn trial_sampler_stop(s: &mut Script) {
    s.line(r#">"C:\Out\sampler.stop" echo stop"#);
    wait(s, 3);
}

/// The first lines of a step of the early trial.
fn early_header(n: u32, title: &str) -> Script {
    step_header(EARLY_TRIAL_NAME, n, title)
}

/// The first lines of a step of a Round F trial. The paths are written out (`C:\Out\<n>`), not through a variable, so that the
/// tests can read each one.
fn step_header(trial: &str, n: u32, title: &str) -> Script {
    let mut s = Script::default();
    s.line("@echo off");
    s.line("setlocal");
    // STATE and RC are what done.txt says: "done" and 0, or "failed" and the exit code of the call that stopped the step.
    s.line("set STATE=done");
    s.line("set RC=0");
    s.line(format!(
        "rem Step {n}: {title}. Generated by cargo xtask sandbox --trial {trial}; meant for Windows Sandbox only."
    ));
    s.line(format!(r#"if not exist "C:\Out\{n}" mkdir "C:\Out\{n}""#));
    s.line(format!("echo Step {n}: {title}"));
    s
}

/// The last lines of a step: the done file (the last thing written), then the message and the pause.
fn early_finish(s: &mut Script, n: u32) {
    s.line(
        r#"(echo %STATE%& echo exit code %RC%& echo %DATE% %TIME%)"#.to_owned()
            + &format!(r#" > "C:\Out\{n}\done.txt""#),
    );
    s.line(format!("echo Step {n} is finished. You can close this window."));
    s.line("pause");
}

/// The first part of step 1 of both Round F trials: the hash check of the payload, then the password of the Sandbox user (`net user`,
/// once through a UAC prompt of the Sandbox when the plain call fails). It jumps to the labels of [`prep_labels`].
fn prep_check_and_password(s: &mut Script) {
    s.line(ps(concat!(
        r"$bad=0; Set-Content 'C:\Out\1\hash-check.txt' ''; foreach($l in Get-Content 'C:\Trial\SHA256SUMS.txt'){ if(-not $l){ continue }; ",
        r"$p=$l -split ' \*',2; $h=(Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path 'C:\Trial' $p[1])).Hash.ToLower(); ",
        r"if($h -ne $p[0]){ $bad++; Add-Content 'C:\Out\1\hash-check.txt' ('MISMATCH '+$p[1]) } ",
        r"else { Add-Content 'C:\Out\1\hash-check.txt' ('ok '+$p[1]) } }; if($bad -gt 0){ exit 1 } else { exit 0 }"
    )));
    s.line(r#"set RC=%ERRORLEVEL%"#);
    s.line(r#"if not "%RC%"=="0" goto :badhash"#);
    s.line(format!(
        r#"net user {EARLY_USER} {EARLY_PASSWORD} > "C:\Out\1\net-user.txt" 2>&1"#
    ));
    // The exit code is read into RC at once and compared as text: a negative NTSTATUS exit code (a program that cannot start)
    // is not caught by `if errorlevel 1`, which only tests for 1 and above. The Sandbox may be in any language, so the exit
    // code is what is judged, never the words net user prints.
    s.line(r#"set RC=%ERRORLEVEL%"#);
    // A double-clicked step is not elevated (the Sandbox user's token is filtered), and net user needs it: ask once, inside the
    // Sandbox, through the same UAC prompt the lock steps raise (05-114).
    s.line(r#"if not "%RC%"=="0" goto :elevate"#);
    s.line(":passwordset");
    s.line(r#">"C:\Out\1\net-user-exit.txt" echo %RC%"#);
    s.line("echo.");
    s.line(format!(
        "echo The password of this Sandbox user ({EARLY_USER}) is now: {EARLY_PASSWORD}"
    ));
    s.line("echo You need it to unlock the Sandbox in the next steps. Keep this window until you have read it.");
    s.line("echo.");
}

/// The labels that [`prep_check_and_password`] jumps to: the hash mismatch, the prompt and the refused prompt.
fn prep_labels(s: &mut Script) {
    s.line(":badhash");
    s.line(
        "echo The files in C:\\Trial do not match SHA256SUMS.txt: nothing was changed. See C:\\Out\\1\\hash-check.txt.",
    );
    s.line("pause");
    s.line("exit /b 1");
    s.line(":elevate");
    s.line("echo Windows asks for permission once, to set the password of this Sandbox user: choose Yes.");
    s.line(ps(&format!(
        "$p=Start-Process -FilePath 'cmd.exe' -Verb RunAs -Wait -PassThru -ArgumentList '/c','net user {EARLY_USER} {EARLY_PASSWORD} > C:\\Out\\1\\net-user.txt 2>&1'; exit $p.ExitCode"
    )));
    s.line(r#"set RC=%ERRORLEVEL%"#);
    s.line(r#"if not "%RC%"=="0" goto :needadmin"#);
    s.line("goto :passwordset");
    s.line(":needadmin");
    s.line(r#">"C:\Out\1\net-user-exit.txt" echo %RC%"#);
    s.line("echo The password could not be set (exit code %RC%, see C:\\Out\\1\\net-user.txt). Close this window and run this step again, and choose Yes when Windows asks for permission.");
    s.line("pause");
    s.line("exit /b 1");
}

/// Step 1: the hashes of the payload, the password, the status before anything is installed and the sampler.
fn early_prep() -> Script {
    let mut s = early_header(
        1,
        "check the files, set the password, record the state before and start the sampler",
    );
    prep_check_and_password(&mut s);
    s.line(format!(
        r#""{EARLY_XTASK}" lockscreen status > "C:\Out\1\status-before.txt" 2>&1"#
    ));
    // The development client must start here, or no lock step could apply anything: stop before any lock step can run.
    s.line(r#"set RC=%ERRORLEVEL%"#);
    s.line(r#">"C:\Out\1\status-exit.txt" echo %RC%"#);
    s.line(r#"if not "%RC%"=="0" goto :xtaskfailed"#);
    trial_sampler_start(&mut s);
    wait(&mut s, 2);
    s.line("goto :finish");
    prep_labels(&mut s);
    s.line(":xtaskfailed");
    s.line("echo The development client (C:\\Trial\\tools\\xtask.exe) did not run: exit code %RC%, see C:\\Out\\1\\status-before.txt. No lock step can work; nothing was locked.");
    s.line("pause");
    s.line("exit /b 1");
    s.line(":finish");
    early_finish(&mut s, 1);
    s
}

/// What one lock step runs before it locks.
enum LockVerb {
    /// `lockscreen apply` with these flags.
    Apply {
        medium: &'static str,
        theme: &'static str,
        fit: &'static str,
        sound: bool,
    },
    /// `lockscreen remove`.
    Remove,
}

/// After the lock: the wait for LogonUI to start (30 s), the jump to `:records` when it did not, and the wait for it to end (15 min).
fn lock_waits(s: &mut Script, n: u32) {
    // LogonUI has to start within 30 s.
    s.line(ps(&format!(
        "$w=0; while($w -lt 60 -and -not (Get-Process -Name LogonUI -ErrorAction SilentlyContinue)){{ Start-Sleep -Milliseconds 500; $w++ }}; \
         Set-Content 'C:\\Out\\{n}\\logonui-start-seconds.txt' ($w/2); if($w -ge 60){{ exit 1 }} else {{ exit 0 }}"
    )));
    s.line(format!(
        r#"if errorlevel 1 >"C:\Out\{n}\lock-failed.txt" echo LogonUI did not start within 30 seconds"#
    ));
    s.line(format!(r#"if exist "C:\Out\{n}\lock-failed.txt" goto :records"#));
    // ... and has to end within 15 minutes after the unlock.
    s.line(ps(&format!(
        "$w=0; while($w -lt 1800 -and (Get-Process -Name LogonUI -ErrorAction SilentlyContinue)){{ Start-Sleep -Milliseconds 500; $w++ }}; \
         Set-Content 'C:\\Out\\{n}\\logonui-end-seconds.txt' ($w/2); if($w -ge 1800){{ exit 1 }} else {{ exit 0 }}"
    )));
    s.line(format!(
        r#"if errorlevel 1 >"C:\Out\{n}\unlock-failed.txt" echo LogonUI was still running 15 minutes after the lock"#
    ));
}

/// Steps 2..5: the verb, the byte length of the log, the lock, the wait for LogonUI to start and to end, then the records.
fn early_lock(n: u32, title: &str, verb: &LockVerb) -> Script {
    let mut s = early_header(n, title);
    s.line(r#"if not exist "C:\Out\1\done.txt" goto :needprep"#);
    // A run again starts from no marker of an earlier try.
    for marker in [
        "lock-failed.txt",
        "unlock-failed.txt",
        "folder-absent.txt",
        "provider-class-present.txt",
        "provider-list-present.txt",
        "provider-checked.txt",
    ] {
        s.line(format!(r#"del "C:\Out\{n}\{marker}" 2>nul"#));
    }
    match verb {
        LockVerb::Apply {
            medium,
            theme,
            fit,
            sound,
        } => {
            let unmute = if *sound { " --unmute" } else { "" };
            s.line(format!(
                r#""{EARLY_XTASK}" lockscreen apply --helper "{EARLY_HELPER}" --medium "C:\Trial\media\{medium}" --theme {theme} --fit {fit}{unmute} > "C:\Out\{n}\apply.txt" 2>&1"#
            ));
        }
        LockVerb::Remove => {
            s.line(format!(
                r#""{EARLY_XTASK}" lockscreen remove --helper "{EARLY_HELPER}" > "C:\Out\{n}\apply.txt" 2>&1"#
            ));
        }
    }
    // The exit code is compared as text: a program that cannot start exits with a negative NTSTATUS (0xC0000135 is
    // -1073741515), and `if errorlevel 1` is false for it, so a failed call would go on to lock the Sandbox (05-114 run 1).
    s.line(r#"set RC=%ERRORLEVEL%"#);
    s.line(format!(r#">"C:\Out\{n}\exitcode.txt" echo %RC%"#));
    s.line(r#"if not "%RC%"=="0" goto :failed"#);
    // The length of the log before this lock; a form cmd cannot read as a handle redirect (echo 0> would redirect handle 0).
    s.line(format!(
        r#"if exist "{EARLY_LOG}" (for %%A in ("{EARLY_LOG}") do (echo %%~zA)> "C:\Out\{n}\log-before.txt") else ((echo 0)> "C:\Out\{n}\log-before.txt")"#
    ));
    s.line(format!(r#">"C:\Out\{n}\locked-at.txt" echo %DATE% %TIME%"#));
    s.line("echo.");
    s.line("echo Windows will lock this Sandbox in 5 seconds. Watch the lock screen for 10 seconds, then unlock with the password:");
    s.line(format!("echo     {EARLY_PASSWORD}"));
    s.line("ping -n 6 127.0.0.1 >nul");
    s.line(LOCK_LINE);
    lock_waits(&mut s, n);
    // Each lock's records go into its own folder before anything else changes.
    s.line(":records");
    s.line(format!(
        r#"if not exist "{EARLY_FOLDER}" >"C:\Out\{n}\folder-absent.txt" echo no install folder"#
    ));
    provider_markers(&mut s, n);
    for file in [r"Logs\LockScreen.log", "Status.json", "Config.json"] {
        s.line(format!(
            r#"if exist "{EARLY_FOLDER}\{file}" copy /y "{EARLY_FOLDER}\{file}" "C:\Out\{n}\" >nul"#
        ));
    }
    s.line("goto :finish");
    s.line(":needprep");
    s.line("echo Run step 1 first: it checks the files and sets the password you need to unlock this Sandbox. Nothing was started.");
    s.line("pause");
    s.line("exit /b 1");
    // A failed call ends the step here, before the countdown and the lock; done.txt says "failed" and the exit code.
    s.line(":failed");
    s.line("set STATE=failed");
    s.line(format!(
        "echo The development client failed with exit code %RC% (see C:\\Out\\{n}\\apply.txt). The Sandbox was NOT locked and nothing else was done in this step."
    ));
    s.line(":finish");
    early_finish(&mut s, n);
    s
}

/// The two provider key markers of a lock step and the proof that it looked, written after its lock (05-114 C-d reads them for the Off step).
fn provider_markers(s: &mut Script, n: u32) {
    // Whether the two provider keys are still there after this lock (05-114 C-d reads these for the Off step).
    for (key, marker) in [
        (
            format!(r"HKLM\SOFTWARE\Classes\CLSID\{EARLY_CLSID}"),
            "provider-class-present.txt",
        ),
        (
            format!(
                r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{EARLY_CLSID}"
            ),
            "provider-list-present.txt",
        ),
    ] {
        s.line(format!(
            r#"reg query "{key}" /reg:64 >nul 2>&1 && >"C:\Out\{n}\{marker}" echo present"#
        ));
    }
    s.line(format!(r#">"C:\Out\{n}\provider-checked.txt" echo checked"#));
}

/// The Application event log lines of LogonUI and the lock screen DLL and the WER folders that name them, into `C:\Out\<n>\`.
fn events_and_wer(s: &mut Script, n: u32) {
    let n = n.to_string();
    s.line(ps(&"Get-WinEvent -FilterHashtable @{LogName='Application'} -ErrorAction SilentlyContinue | \
         Where-Object { $_.ProviderName -like '*LogonUI*' -or $_.Message -match 'LogonUI|sucrose_lockscreen' } | \
         Format-List TimeCreated,ProviderName,Id,LevelDisplayName,Message | Out-String | Set-Content 'C:\\Out\\@N@\\application-events.txt'".replace("@N@", &n)));
    s.line(ps(&"$o='C:\\Out\\@N@\\wer-folders.txt'; Set-Content $o ''; \
         foreach($d in @((Join-Path $env:ProgramData 'Microsoft\\Windows\\WER'),(Join-Path $env:LOCALAPPDATA 'Microsoft\\Windows\\WER'))){ \
         if(Test-Path $d){ Get-ChildItem -Path $d -Recurse -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'LogonUI|sucrose' } | \
         Select-Object -ExpandProperty FullName | Add-Content $o } }".replace("@N@", &n)));
}

/// Step 6: the final record of everything the lock screen left behind, then the sampler is stopped.
fn early_record() -> Script {
    let mut s = early_header(6, "the final record");
    for file in [r"Logs\LockScreen.log", "Status.json", "Config.json", "Guard.json"] {
        s.line(format!(
            r#"if exist "{EARLY_FOLDER}\{file}" copy /y "{EARLY_FOLDER}\{file}" "C:\Out\6\" >nul"#
        ));
    }
    s.line(r#"reg query "HKLM\SOFTWARE\Classes\CLSID\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}" /s /reg:64 > "C:\Out\6\provider-class.txt" 2>&1"#);
    s.line(r#"reg query "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}" /reg:64 > "C:\Out\6\provider-list.txt" 2>&1"#);
    s.line(r#"dir /s /b "C:\Program Files\Sucrose" > "C:\Out\6\folder.txt" 2>&1"#);
    s.line(format!(
        r#""{EARLY_XTASK}" lockscreen status > "C:\Out\6\status-after.txt" 2>&1"#
    ));
    events_and_wer(&mut s, 6);
    trial_sampler_stop(&mut s);
    early_finish(&mut s, 6);
    s
}

/// The six steps as (file name, text).
fn early_steps() -> Vec<(String, String)> {
    let apply = |medium, theme, fit, sound| LockVerb::Apply {
        medium,
        theme,
        fit,
        sound,
    };
    vec![
        ("1-prep.cmd".to_owned(), early_prep().text()),
        (
            "2-video.cmd".to_owned(),
            early_lock(
                2,
                "lock with the H.264 video (Cover, muted)",
                &apply("h264.mp4", "RoundF-Video", "cover", false),
            )
            .text(),
        ),
        (
            "3-gif.cmd".to_owned(),
            early_lock(
                3,
                "lock with the GIF (Fit)",
                &apply("anim.gif", "RoundF-Gif", "fit", false),
            )
            .text(),
        ),
        (
            "4-sound.cmd".to_owned(),
            early_lock(
                4,
                "lock with the tone video and its sound",
                &apply("tone.avi", "RoundF-Tone", "cover", true),
            )
            .text(),
        ),
        (
            "5-off.cmd".to_owned(),
            early_lock(5, "turn the lock screen off and lock once more", &LockVerb::Remove).text(),
        ),
        ("6-record.cmd".to_owned(), early_record().text()),
    ]
}

/// The `.wsb` of the early trial: networking off, the payload read-only as `C:\Trial`, `out` writable as `C:\Out`.
fn early_wsb(payload: &str, out: &str) -> String {
    trial_wsb(false, payload, out)
}

/// The `.wsb` of a Round F trial; `networking` is on only where a step has to download (the setup of the final trial fetches the
/// Visual C++ runtime, which the Sandbox does not have). The payload is read-only as `C:\Trial`, `out` writable as `C:\Out`.
fn trial_wsb(networking: bool, payload: &str, out: &str) -> String {
    let networking = if networking { "Enable" } else { "Disable" };
    let escape = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<Configuration>\n  <VGpu>Default</VGpu>\n  <Networking>{networking}</Networking>\n  <MappedFolders>\n    <MappedFolder>\n      \
         <HostFolder>{}</HostFolder>\n      <SandboxFolder>{SANDBOX_PAYLOAD}</SandboxFolder>\n      <ReadOnly>true</ReadOnly>\n    </MappedFolder>\n    \
         <MappedFolder>\n      <HostFolder>{}</HostFolder>\n      <SandboxFolder>{SANDBOX_OUT}</SandboxFolder>\n      <ReadOnly>false</ReadOnly>\n    </MappedFolder>\n  \
         </MappedFolders>\n</Configuration>\n",
        escape(payload),
        escape(out)
    )
}

/// The lower-case hex SHA-256 of a file.
fn sha256_of(path: &Path) -> Result<String, String> {
    use sha2::{Digest as _, Sha256};
    use std::io::Read as _;
    let mut file = fs::File::open(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Refuses a program or library of the trial that imports the Visual C++ runtime (`VCRUNTIME140.dll`, `VCRUNTIME140_1.dll`,
/// `MSVCP140.dll`): the Sandbox has none, so the program would not start. Other files (the media) are not looked at.
fn refuse_vc_runtime(from: &Path, relative: &Path) -> Result<(), String> {
    let name = relative.display().to_string();
    let is_image = from
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe") || extension.eq_ignore_ascii_case("dll"));
    if !is_image {
        return Ok(());
    }
    let bytes = fs::read(from).map_err(|error| format!("cannot read {}: {error}", from.display()))?;
    let names = pe_imports::imports(&bytes).map_err(|error| format!("{name} is not a readable program: {error}"))?;
    pe_imports::check_no_vc_runtime(&names).map_err(|refused| {
        format!(
            "{name} imports {} and the Sandbox has no Visual C++ runtime, so it would not start: link it with the static runtime (its build.rs) and build it again; nothing was written",
            refused.join(", ")
        )
    })
}

/// Writes the early trial under `root` from the app folder `app` and the media folder `media`. Writes text and copies files only;
/// nothing it writes is run or opened here.
fn generate_early(app: &Path, media: &Path, root: &Path) -> Result<(), String> {
    let mut sources: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (name, place_in) in EARLY_APP_FILES {
        let from = app.join(name);
        if !from.is_file() {
            return Err(format!("{name} is missing: {} is not a file (--app)", from.display()));
        }
        sources.push((from, PathBuf::from(place_in).join(name)));
    }
    for name in EARLY_MEDIA {
        let from = media.join(name);
        if !from.is_file() {
            return Err(format!("{name} is missing: {} is not a file (--media)", from.display()));
        }
        sources.push((from, PathBuf::from("media").join(name)));
    }
    // A program of the trial has to start in a Sandbox without the Visual C++ runtime (05-114 run 1: xtask.exe imported
    // VCRUNTIME140.dll and the whole run failed): refuse before anything is written.
    for (from, relative) in &sources {
        refuse_vc_runtime(from, relative)?;
    }
    let payload = root.join("payload");
    let out = root.join("out");
    if payload.exists() {
        fs::remove_dir_all(&payload).map_err(|error| format!("cannot clear {}: {error}", payload.display()))?;
    }
    fs::create_dir_all(&out).map_err(|error| format!("cannot create {}: {error}", out.display()))?;
    let mut sums = String::new();
    for (from, relative) in &sources {
        place(from, &payload.join(relative))?;
        sums.push_str(&format!(
            "{} *{}\n",
            sha256_of(from)?,
            relative.display().to_string().replace('/', "\\")
        ));
        println!("payload {} <- {}", relative.display(), from.display());
    }
    fs::write(payload.join("SHA256SUMS.txt"), sums).map_err(|error| format!("cannot write SHA256SUMS.txt: {error}"))?;
    let steps = payload.join("steps");
    fs::create_dir_all(&steps).map_err(|error| format!("cannot create {}: {error}", steps.display()))?;
    for (file, text) in early_steps() {
        fs::write(steps.join(&file), crlf(&text)).map_err(|error| format!("cannot write {file}: {error}"))?;
    }
    let host = |path: &Path| -> Result<String, String> {
        let absolute =
            std::path::absolute(path).map_err(|error| format!("cannot resolve {}: {error}", path.display()))?;
        Ok(absolute.display().to_string().trim_start_matches(r"\\?\").to_owned())
    };
    let file = root.join(format!("{EARLY_TRIAL_NAME}.wsb"));
    fs::write(&file, early_wsb(&host(&payload)?, &host(&out)?))
        .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    println!("wrote {}", file.display());
    println!(
        "nothing was started: open the .wsb yourself, then double-click the step files in C:\\Trial\\steps one after the other"
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------
// The final lock screen trial of Round F (05-121): the installed package, the Portal's own dialog, the lock steps and the records.

/// The Status.json of the lock screen in the Sandbox; the still-image step writes it (one permission prompt).
const FINAL_STATUS: &str = r"C:\Program Files\Sucrose\LockScreen\Status.json";

/// The themes the scratch library has to hold (the H.264 clip, the tone video and the animated GIF).
const FINAL_THEMES: [&str; 3] = ["video-file", "tone-video", "gif-anim"];

/// What the elevated PowerShell of the still-image step runs: the status of 05-109 for the build and revision of this Sandbox, with the
/// elements not found (the only way to make the still-image path run on a build where they exist; the Sandbox only). The text sits in
/// single quotes inside the single-quoted argument of the outer line, so each quote is doubled.
const FINAL_STILL_WRITE: &str = "try { $k=Get-ItemProperty ''HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion''; \
    $j=[pscustomobject]@{build=[int]$k.CurrentBuildNumber;ubr=[int]$k.UBR;elements=''not_found'';decoder=$null;end=$null} | ConvertTo-Json -Compress; \
    [IO.File]::WriteAllText(''C:\\Program Files\\Sucrose\\LockScreen\\Status.json'',$j,(New-Object Text.UTF8Encoding $false)); exit 0 } catch { exit 1 }";

/// The two keys of the credential provider.
fn provider_keys() -> [String; 2] {
    [
        format!(r"HKLM\SOFTWARE\Classes\CLSID\{EARLY_CLSID}"),
        format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{EARLY_CLSID}"),
    ]
}

/// The first lines of a step of the final trial and its start time (ISO 8601 with the offset, as the sampler writes its times) in
/// `C:\Out\<n>\<prefix>started.txt`.
fn final_header(n: u32, title: &str, prefix: &str) -> Script {
    let mut s = step_header(FINAL_TRIAL_NAME, n, title);
    final_stamp(&mut s, n, &format!("{prefix}started.txt"));
    s
}

/// Writes the current time in ISO 8601 to `C:\Out\<n>\<file>`.
fn final_stamp(s: &mut Script, n: u32, file: &str) {
    s.line(ps(&format!("Get-Date -Format o | Set-Content 'C:\\Out\\{n}\\{file}'")));
}

/// The last lines of a step: the end time, then `marker` (the last thing written: it says `done` or `failed` and the exit code), then
/// the message and the pause.
fn final_finish(s: &mut Script, n: u32, prefix: &str, marker: &str) {
    final_stamp(s, n, &format!("{prefix}ended.txt"));
    s.line(
        r#"(echo %STATE%& echo exit code %RC%& echo %DATE% %TIME%)"#.to_owned()
            + &format!(r#" > "C:\Out\{n}\{marker}""#),
    );
    s.line(format!("echo Step {n} is finished. You can close this window."));
    s.line("pause");
}

/// A step that needs step 1: it stops, locking nothing and writing nothing, unless step 1 ended with `done` (a failed step 1 wrote
/// `failed`). Judged by the exit code of `findstr`, never by words.
fn need_prep(s: &mut Script) {
    s.line(r#"findstr /x /c:"done" "C:\Out\1\done.txt" >nul 2>&1"#);
    s.line("set RC=%ERRORLEVEL%");
    s.line(r#"if not "%RC%"=="0" goto :needprep"#);
}

/// The label `need_prep` jumps to.
fn need_prep_label(s: &mut Script) {
    s.line(":needprep");
    s.line("echo Run step 1 first and wait until it says it is finished: it installs Sucrose and sets the password you need to unlock this Sandbox. Nothing was started.");
    s.line("pause");
    s.line("exit /b 1");
}

/// Copies the service's log files of the Sandbox user into the Log folder of the step's own out folder.
fn service_log_copy(s: &mut Script, n: u32) {
    s.line(format!(r#"mkdir "C:\Out\{n}\Log" 2>nul"#));
    s.line(format!(
        r#"if exist "%APPDATA%\Sucrose\Log\*.log" copy /y "%APPDATA%\Sucrose\Log\*.log" "C:\Out\{n}\Log\" >nul 2>&1"#
    ));
}

/// What the Apply before a step left, read before anything else happens: the provider keys, the folder, `Config.json` and
/// `Status.json` (copied under other names, so the copies after the lock stay apart), the service log and a marker that it looked.
fn apply_records(s: &mut Script, n: u32) {
    for (key, marker) in provider_keys()
        .into_iter()
        .zip(["apply-provider-class-present.txt", "apply-provider-list-present.txt"])
    {
        s.line(format!(
            r#"reg query "{key}" /reg:64 >nul 2>&1 && >"C:\Out\{n}\{marker}" echo present"#
        ));
    }
    s.line(format!(
        r#"if exist "{EARLY_FOLDER}" >"C:\Out\{n}\apply-folder-present.txt" echo present"#
    ));
    for (file, copy) in [
        ("Config.json", "Config-before.json"),
        ("Status.json", "Status-before.json"),
    ] {
        s.line(format!(
            r#"if exist "{EARLY_FOLDER}\{file}" copy /y "{EARLY_FOLDER}\{file}" "C:\Out\{n}\{copy}" >nul"#
        ));
    }
    service_log_copy(s, n);
    s.line(format!(r#">"C:\Out\{n}\apply-recorded.txt" echo recorded"#));
}

/// The markers `apply_records` and a lock step write; an earlier try's copy is removed first.
const FINAL_MARKERS: [&str; 10] = [
    "lock-failed.txt",
    "unlock-failed.txt",
    "folder-absent.txt",
    "provider-class-present.txt",
    "provider-list-present.txt",
    "provider-checked.txt",
    "apply-provider-class-present.txt",
    "apply-provider-list-present.txt",
    "apply-folder-present.txt",
    "apply-recorded.txt",
];

/// Step 1: the hashes, the password, the library into the Sandbox user's data folder with the privacy keys pinned, the sampler and the
/// silent install of the package (the setup starts the service, which opens the Portal).
fn final_prep(installer: &str) -> Script {
    let mut s = final_header(
        1,
        "check the files, set the password, copy the library, install Sucrose and start the sampler",
        "",
    );
    prep_check_and_password(&mut s);
    // The state before anything is installed: a report only, no step depends on it.
    s.line(format!(
        r#""{EARLY_XTASK}" lockscreen status > "C:\Out\1\status-before.txt" 2>&1"#
    ));
    s.line(r#">"C:\Out\1\status-exit.txt" echo %ERRORLEVEL%"#);
    // The scratch data folder (Setting\Sucrose.json and Library\) becomes the Sandbox user's data folder before the install.
    s.line(r#"xcopy /e /i /y /q "C:\Trial\library" "%APPDATA%\Sucrose" > "C:\Out\1\copy-library.txt" 2>&1"#);
    s.line("set RC=%ERRORLEVEL%");
    s.line(r#">"C:\Out\1\copy-exit.txt" echo %RC%"#);
    s.line(r#"if not "%RC%"=="0" goto :copyfailed"#);
    // The keys that would send something to the real service are false before anything starts (D-03), the consent is answered, and the
    // library location (a path of the host that made the library) points at the copy in this Sandbox's data folder.
    s.line(ps(&rust_json_code(
        "@('General','ConsentAnswered',$true),@('General','TelemetryData',$false),@('General','ExceptionData',$false),@('Hook','DiscordConnect',$false),@('Update','Auto',$false),@('Library','Location',(Join-Path $env:APPDATA 'Sucrose\\Library'))",
    )));
    s.line(r#"type "%APPDATA%\Sucrose\Setting\Sucrose.json" > "C:\Out\1\sucrose-json-before.txt" 2>&1"#);
    trial_sampler_start(&mut s);
    s.line("echo.");
    s.line("echo Sucrose is being installed now. Windows may ask for permission to install the Visual C++ runtime (the setup downloads it from Microsoft, so the Sandbox needs its network): choose Yes.");
    s.line("echo Wait here until this window says the step is finished.");
    s.line("echo.");
    final_stamp(&mut s, 1, "install-started.txt");
    s.line(format!(r#"start /wait "" "{SANDBOX_PAYLOAD}\rust\{installer}" /s"#));
    s.line("set RC=%ERRORLEVEL%");
    s.line(r#">"C:\Out\1\install-exit.txt" echo %RC%"#);
    s.line(r#"if not "%RC%"=="0" goto :installfailed"#);
    wait(&mut s, 20);
    // The setup starts the service itself; when no service of the App folder runs, say so and start it.
    s.line(ps(
        r"$a=Join-Path $env:LOCALAPPDATA 'Sucrose\App\sucrose.exe'; if(-not (Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -ieq $a) })){ Set-Content 'C:\Out\1\service-started-by-step.txt' 'yes'; Start-Process -FilePath $a }",
    ));
    wait(&mut s, 10);
    s.line(ps(
        r"Get-Process | Where-Object { $_.Name -like 'sucrose*' } | Select-Object Name,Id,Path | Format-List | Out-String | Set-Content 'C:\Out\1\processes.txt'",
    ));
    s.line(r#"type "%APPDATA%\Sucrose\Setting\Sucrose.json" > "C:\Out\1\sucrose-json-after.txt" 2>&1"#);
    s.line("goto :finish");
    prep_labels(&mut s);
    s.line(":copyfailed");
    s.line("set STATE=failed");
    s.line("echo The library could not be copied (exit code %RC%, see C:\\Out\\1\\copy-library.txt). Sucrose was NOT installed.");
    s.line("goto :finish");
    s.line(":installfailed");
    s.line("set STATE=failed");
    s.line("echo The installer failed with exit code %RC%. No lock step will run until this step is run again and finishes.");
    s.line(":finish");
    final_finish(&mut s, 1, "", "done.txt");
    s
}

/// Steps 2..6 (6 is `6-lock.cmd`): what the Apply left, the byte length of the DLL's log, the lock, the wait for LogonUI to start and to
/// end, then the records of this lock into its own folder.
fn final_lock(n: u32, title: &str, expect: &str) -> Script {
    let mut s = final_header(n, title, "");
    need_prep(&mut s);
    for marker in FINAL_MARKERS {
        s.line(format!(r#"del "C:\Out\{n}\{marker}" 2>nul"#));
    }
    apply_records(&mut s, n);
    // The length of the log before this lock; a form cmd cannot read as a handle redirect (echo 0> would redirect handle 0).
    s.line(format!(
        r#"if exist "{EARLY_LOG}" (for %%A in ("{EARLY_LOG}") do (echo %%~zA)> "C:\Out\{n}\log-before.txt") else ((echo 0)> "C:\Out\{n}\log-before.txt")"#
    ));
    final_stamp(&mut s, n, "locked-at.txt");
    s.line("echo.");
    s.line("echo Windows will lock this Sandbox in 5 seconds. Watch the lock screen for 10 seconds, then unlock with the password:");
    s.line(format!("echo     {EARLY_PASSWORD}"));
    s.line(format!("echo What you should see: {expect}"));
    s.line("ping -n 6 127.0.0.1 >nul");
    s.line(LOCK_LINE);
    lock_waits(&mut s, n);
    final_stamp(&mut s, n, "unlocked-at.txt");
    // Each lock's records go into its own folder before anything else changes.
    s.line(":records");
    s.line(format!(
        r#"if not exist "{EARLY_FOLDER}" >"C:\Out\{n}\folder-absent.txt" echo no install folder"#
    ));
    provider_markers(&mut s, n);
    for file in [r"Logs\LockScreen.log", "Status.json", "Config.json"] {
        s.line(format!(
            r#"if exist "{EARLY_FOLDER}\{file}" copy /y "{EARLY_FOLDER}\{file}" "C:\Out\{n}\" >nul"#
        ));
    }
    s.line("goto :finish");
    need_prep_label(&mut s);
    s.line(":finish");
    final_finish(&mut s, n, "", "done.txt");
    s
}

/// Step 6, first half: the status of the still-image case. The write needs an administrator, so the step raises the Sandbox's own
/// permission prompt once; nothing is written when it is refused. The status is written only inside that elevated call.
fn final_still() -> Script {
    let mut s = final_header(
        6,
        "make this Sandbox report that the lock screen elements were not found",
        "still-",
    );
    need_prep(&mut s);
    s.line(format!(r#"if not exist "{FINAL_STATUS}" goto :nostatus"#));
    s.line(format!(
        r#"copy /y "{FINAL_STATUS}" "C:\Out\6\still-status-before.json" >nul"#
    ));
    s.line("echo.");
    s.line("echo This writes a status that says the lock screen elements were not found on this Windows build (only inside this Sandbox), so the still picture path runs.");
    s.line("echo Windows asks for permission once: choose Yes.");
    s.line(ps(&format!(
        "$p=Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -PassThru -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-Command','{FINAL_STILL_WRITE}'; exit $p.ExitCode"
    )));
    s.line("set RC=%ERRORLEVEL%");
    s.line(r#">"C:\Out\6\still-exit.txt" echo %RC%"#);
    s.line(r#"if not "%RC%"=="0" goto :failed"#);
    s.line(format!(
        r#"copy /y "{FINAL_STATUS}" "C:\Out\6\still-status-after.json" >nul"#
    ));
    s.line("goto :finish");
    s.line(":nostatus");
    s.line("set STATE=failed");
    s.line("set RC=2");
    s.line("echo There is no Status.json: turn the lock screen on in Sucrose and press Apply to Lock Screen first, then run this step again.");
    s.line("goto :finish");
    need_prep_label(&mut s);
    s.line(":failed");
    s.line("set STATE=failed");
    s.line("echo The status was NOT written (exit code %RC%): the permission was refused or the write failed. Run this step again and choose Yes.");
    s.line(":finish");
    final_finish(&mut s, 6, "still-", "still.txt");
    s
}

/// Step 7: the uninstaller of the Uninstall entry with its window, then the records of what it left.
fn final_uninstall() -> Script {
    let mut s = final_header(7, "uninstall Sucrose with its window and record what is left", "");
    need_prep(&mut s);
    for marker in FINAL_MARKERS {
        s.line(format!(r#"del "C:\Out\7\{marker}" 2>nul"#));
    }
    apply_records(&mut s, 7);
    s.line("echo.");
    s.line("echo In the Uninstall Sucrose window press Uninstall and Keep Settings, choose Yes when Windows asks for permission, then press Close.");
    s.line(ps(&uninstall_code("UninstallString", "7")));
    s.line("set RC=%ERRORLEVEL%");
    s.line(r#">"C:\Out\7\exitcode.txt" echo %RC%"#);
    s.line(r#"if not "%RC%"=="0" set STATE=failed"#);
    s.line(format!(
        r#"if not exist "{EARLY_FOLDER}" >"C:\Out\7\folder-absent.txt" echo no install folder"#
    ));
    provider_markers(&mut s, 7);
    s.line(r#"dir /b "%LOCALAPPDATA%\Sucrose" > "C:\Out\7\folders-after.txt" 2>&1"#);
    s.line(r#"dir /s /b "C:\Program Files\Sucrose" > "C:\Out\7\folder.txt" 2>&1"#);
    s.line(r#"reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose" /s > "C:\Out\7\uninstall-entry.txt" 2>&1"#);
    service_log_copy(&mut s, 7);
    s.line("goto :finish");
    need_prep_label(&mut s);
    s.line(":finish");
    final_finish(&mut s, 7, "", "done.txt");
    s
}

/// Step 8: the final record of everything the lock screen left behind, then the sampler is stopped.
fn final_record() -> Script {
    let mut s = final_header(8, "the final record", "");
    for file in [r"Logs\LockScreen.log", "Status.json", "Config.json", "Guard.json"] {
        s.line(format!(
            r#"if exist "{EARLY_FOLDER}\{file}" copy /y "{EARLY_FOLDER}\{file}" "C:\Out\8\" >nul"#
        ));
    }
    let [class_key, list_key] = provider_keys();
    s.line(format!(
        r#"reg query "{class_key}" /s /reg:64 > "C:\Out\8\provider-class.txt" 2>&1"#
    ));
    s.line(format!(
        r#"reg query "{list_key}" /reg:64 > "C:\Out\8\provider-list.txt" 2>&1"#
    ));
    s.line(r#"dir /s /b "C:\Program Files\Sucrose" > "C:\Out\8\folder.txt" 2>&1"#);
    s.line(format!(
        r#""{EARLY_XTASK}" lockscreen status > "C:\Out\8\status-after.txt" 2>&1"#
    ));
    events_and_wer(&mut s, 8);
    // The picture files of the service (still-image mode): the state file, the saved previous picture and the rendered picture.
    s.line(r#"dir /s /b "%APPDATA%\Sucrose\LockScreen" > "C:\Out\8\picture-files.txt" 2>&1"#);
    s.line(r#"dir /s /b "%APPDATA%\Sucrose\Cache\LockScreen" >> "C:\Out\8\picture-files.txt" 2>&1"#);
    s.line(r#"mkdir "C:\Out\8\Picture" 2>nul"#);
    s.line(r#"if exist "%APPDATA%\Sucrose\LockScreen\*" copy /y "%APPDATA%\Sucrose\LockScreen\*" "C:\Out\8\Picture\" >nul 2>&1"#);
    s.line(r#"if exist "%APPDATA%\Sucrose\Cache\LockScreen\Picture.png" copy /y "%APPDATA%\Sucrose\Cache\LockScreen\Picture.png" "C:\Out\8\Picture\" >nul 2>&1"#);
    service_log_copy(&mut s, 8);
    trial_sampler_stop(&mut s);
    final_finish(&mut s, 8, "", "done.txt");
    s
}

/// The nine step files of the final trial as (file name, text).
fn final_steps(installer: &str) -> Vec<(String, String)> {
    vec![
        ("1-prep.cmd".to_owned(), final_prep(installer).text()),
        (
            "2-lock.cmd".to_owned(),
            final_lock(
                2,
                "lock with the video, Cover, sound on",
                "a moving video; a quiet tone may play",
            )
            .text(),
        ),
        (
            "3-lock.cmd".to_owned(),
            final_lock(3, "lock with the GIF, Fit", "a moving GIF with black bars").text(),
        ),
        (
            "4-lock.cmd".to_owned(),
            final_lock(
                4,
                "lock with Sync with Desktop on",
                "the video of the desktop, not the GIF",
            )
            .text(),
        ),
        (
            "5-lock.cmd".to_owned(),
            final_lock(
                5,
                "lock after the lock screen was turned off",
                "the normal Windows lock screen",
            )
            .text(),
        ),
        ("6-still.cmd".to_owned(), final_still().text()),
        (
            "6-lock.cmd".to_owned(),
            final_lock(6, "lock in the still picture mode", "a still picture").text(),
        ),
        ("7-uninstall.cmd".to_owned(), final_uninstall().text()),
        ("8-record.cmd".to_owned(), final_record().text()),
    ]
}

/// The absolute host path of `path` in the form a `.wsb` takes.
fn host_path(path: &Path) -> Result<String, String> {
    let absolute = std::path::absolute(path).map_err(|error| format!("cannot resolve {}: {error}", path.display()))?;
    Ok(absolute.display().to_string().trim_start_matches(r"\\?\").to_owned())
}

/// Writes the final trial under `root` from the package folder `packages`, the scratch data folder `library` and the development client
/// `xtask`. Writes text and copies files only; nothing it writes is run or opened here.
fn generate_final(packages: &Path, library: &Path, xtask: &Path, root: &Path) -> Result<(), String> {
    let rust = find_rust_packages(packages)?;
    let installer = rust
        .files
        .iter()
        .find(|(name, _)| *name == rust.x64_exe)
        .map(|(_, path)| path.clone())
        .ok_or_else(|| format!("the x64 installer {} is not among the package files", rust.x64_exe))?;
    let settings = library.join("Setting").join("Sucrose.json");
    if !settings.is_file() {
        return Err(format!(
            "Setting/Sucrose.json is missing: {} is not a file (--library)",
            settings.display()
        ));
    }
    for theme in FINAL_THEMES {
        let folder = library.join("Library").join(theme);
        if !folder.is_dir() {
            return Err(format!(
                "the theme {theme} is missing: {} is not a folder (--library; make it with synth-library --media-fixtures --video-file)",
                folder.display()
            ));
        }
    }
    if !xtask.is_file() {
        return Err(format!(
            "the development client is missing: {} is not a file",
            xtask.display()
        ));
    }
    // The two programs a step runs straight from the payload, before the setup has installed the Visual C++ runtime, must not need it.
    let programs = [
        (installer, vec!["rust".to_owned(), rust.x64_exe.clone()]),
        (xtask.to_owned(), vec!["tools".to_owned(), "xtask.exe".to_owned()]),
    ];
    for (from, parts) in &programs {
        refuse_vc_runtime(from, &parts.iter().collect::<PathBuf>())?;
    }
    let mut sources: Vec<(PathBuf, Vec<String>)> = programs.into_iter().collect();
    let mut library_files = Vec::new();
    files_under(library, &mut library_files);
    for path in library_files {
        let below = path
            .strip_prefix(library)
            .map_err(|error| format!("cannot place {}: {error}", path.display()))?;
        let mut parts = vec!["library".to_owned()];
        parts.extend(
            below
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned()),
        );
        sources.push((path, parts));
    }

    let payload = root.join("payload");
    let out = root.join("out");
    if payload.exists() {
        fs::remove_dir_all(&payload).map_err(|error| format!("cannot clear {}: {error}", payload.display()))?;
    }
    fs::create_dir_all(&out).map_err(|error| format!("cannot create {}: {error}", out.display()))?;
    let mut sums = String::new();
    for (from, parts) in &sources {
        place(from, &payload.join(parts.iter().collect::<PathBuf>()))?;
        sums.push_str(&format!("{} *{}\n", sha256_of(from)?, parts.join("\\")));
        println!("payload {} <- {}", parts.join("\\"), from.display());
    }
    fs::write(payload.join("SHA256SUMS.txt"), sums).map_err(|error| format!("cannot write SHA256SUMS.txt: {error}"))?;
    let steps = payload.join("steps");
    fs::create_dir_all(&steps).map_err(|error| format!("cannot create {}: {error}", steps.display()))?;
    for (file, text) in final_steps(&rust.x64_exe) {
        fs::write(steps.join(&file), crlf(&text)).map_err(|error| format!("cannot write {file}: {error}"))?;
    }
    let file = root.join(format!("{FINAL_TRIAL_NAME}.wsb"));
    fs::write(&file, trial_wsb(true, &host_path(&payload)?, &host_path(&out)?))
        .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    println!("wrote {}", file.display());
    println!(
        "nothing was started: open the .wsb yourself, then double-click the step files in C:\\Trial\\steps one after the other"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch folder removed on drop.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("sucrose-xtask-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn names(x86: bool) -> Names {
        Names {
            classic_exe: installer_name(ArchToken::X64, CLASSIC_RELEASE, Extension::Executable),
            rust_exe: installer_name(ArchToken::X64, "26.11.22.1", Extension::Executable),
            rust_7z: installer_name(ArchToken::X64, "26.11.22.1", Extension::Compressed),
            x86_exe: x86.then(|| installer_name(ArchToken::X86, "26.11.22.1", Extension::Executable)),
            trial_from_exe: installer_name(ArchToken::X64, TRIAL_FROM, Extension::Executable),
        }
    }

    fn script(file: &str, names: &Names) -> String {
        all_scripts(names)
            .into_iter()
            .find(|(name, _)| name == file)
            .map(|(_, text)| text)
            .unwrap_or_else(|| panic!("no step file {file}"))
    }

    /// The index of the first line of `text` that contains `needle`.
    fn line_of(text: &str, needle: &str) -> usize {
        text.lines()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("no line with {needle:?} in:\n{text}"))
    }

    fn index_of(text: &str, needle: &str) -> usize {
        text.find(needle).unwrap_or_else(|| panic!("no {needle:?} in:\n{text}"))
    }

    #[test]
    fn the_wsb_maps_the_payload_read_only_and_the_out_folder_writable() {
        let text = wsb(r"E:\Host\payload", r"E:\Host\out");
        let blocks: Vec<&str> = text.split("<MappedFolder>").skip(1).collect();
        assert_eq!(blocks.len(), 2, "{text}");
        assert!(
            blocks[0].contains(r"<HostFolder>E:\Host\payload</HostFolder>"),
            "{text}"
        );
        assert!(blocks[0].contains(r"<SandboxFolder>C:\Trial</SandboxFolder>"), "{text}");
        assert!(blocks[0].contains("<ReadOnly>true</ReadOnly>"), "{text}");
        assert!(blocks[1].contains(r"<HostFolder>E:\Host\out</HostFolder>"), "{text}");
        assert!(blocks[1].contains(r"<SandboxFolder>C:\Out</SandboxFolder>"), "{text}");
        assert!(blocks[1].contains("<ReadOnly>false</ReadOnly>"), "{text}");
        assert!(text.contains("<Networking>Enable</Networking>"));
        assert!(text.contains("<VGpu>Default</VGpu>"));
        assert!(text.contains(r"<Command>C:\Trial\steps\logon.cmd</Command>"));
        assert!(
            wsb("E:\\a&b", "E:\\c<d").contains("E:\\a&amp;b"),
            "a host path is escaped for XML"
        );
    }

    #[test]
    fn the_steps_name_only_sandbox_paths() {
        let all = all_scripts(&names(true));
        let files: Vec<&str> = all.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(files.len(), 13, "{files:?}");
        for (file, text) in &all {
            assert!(!text.contains("/mnt/"), "{file}");
            assert!(!text.contains("\\\\?\\"), "{file}");
            let bytes = text.as_bytes();
            for (at, window) in bytes.windows(3).enumerate() {
                if window[1] == b':' && window[2] == b'\\' && window[0].is_ascii_alphabetic() {
                    let alone = at == 0 || !bytes[at - 1].is_ascii_alphanumeric();
                    assert!(
                        !alone || window[0].eq_ignore_ascii_case(&b'c'),
                        "{file} names a drive other than C: near {:?}",
                        &text[at.saturating_sub(10)..(at + 30).min(text.len())]
                    );
                }
            }
        }
    }

    #[test]
    fn the_classic_package_is_the_live_x64_asset_with_its_size() {
        let asset = classic_asset(LIVE_LIST.as_bytes()).expect("the live list has it");
        assert_eq!(asset.name, "Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.0.exe");
        assert_eq!(asset.size, 357_392_312);
        assert_eq!(
            asset.url,
            "https://sucrose.soferity.com/Release/v26.11.22.0/Sucrose_Bundle_.NET_Framework_4.8_x64_26.11.22.0.exe"
        );
        assert!(classic_asset(b"[]").is_err(), "an empty list names no package");
        assert!(classic_asset(b"not json").is_err());
    }

    #[test]
    fn the_logon_step_appends_one_record_per_logon() {
        let text = logon_script();
        for line in text.lines().filter(|line| line.contains("logon.txt")) {
            assert!(
                line.contains(">>") || line.contains("Add-Content"),
                "{line}: a record is appended, never written over"
            );
        }
        assert!(text.contains("ping -n 61 127.0.0.1"), "60 s after the start");
        assert!(text.contains("tasklist /v /fi \"imagename eq sucrose.exe\""));
        assert!(text.contains("tasklist /v /fi \"imagename eq sucrose-portal.exe\""));
        assert!(text.contains("LastBootUpTime"), "the boot time");
        assert!(text.contains("%DATE% %TIME%"), "the time");
        assert!(text.contains("Path"), "the image paths");
        assert!(
            line_of(&text, "ping -n 61") < line_of(&text, "tasklist /v"),
            "the wait comes first"
        );
        assert!(
            !text.contains("pin.cmd") && !text.contains("sucrose-setup"),
            "logon starts nothing"
        );
    }

    #[test]
    fn the_like_csharp_step_checks_the_magic_and_runs_the_exe_named_after_the_archive_with_s() {
        let names = names(false);
        let text = script("2-like-classic-updater.cmd", &names);
        let copy = index_of(
            &text,
            &format!(
                r#"copy /y "C:\Trial\rust\{}" "%BUNDLE%\{}""#,
                names.rust_7z, names.rust_7z
            ),
        );
        let magic = index_of(&text, "377abcaf271c00");
        let tar = index_of(&text, &format!(r#"tar -xf "%BUNDLE%\{}" -C "%BUNDLE%""#, names.rust_7z));
        let run = index_of(&text, &format!(r#"start /wait "" "%BUNDLE%\{}" /s"#, names.rust_exe));
        assert!(copy < magic && magic < tar && tar < run, "{text}");
        assert!(text.contains(r#"set "BUNDLE=%APPDATA%\Sucrose\Cache\Bundle""#));
        assert_eq!(
            names.rust_exe.strip_suffix(".exe"),
            names.rust_7z.strip_suffix(".7z"),
            "the exe is named after the archive"
        );
        assert!(
            text.contains("if errorlevel 1 goto :badmagic2"),
            "a bad magic stops the run"
        );
        assert!(
            line_of(&text, "if errorlevel 1 goto :badmagic2") < line_of(&text, "tar -xf"),
            "the magic comes before tar"
        );
        let first = script("1-classic.cmd", &names);
        assert!(first.contains(&format!(
            r#"start /wait "" "C:\Trial\classic\{}" /s"#,
            names.classic_exe
        )));
        assert!(
            !first.contains("schtasks /Create"),
            "ONLOGON of schtasks needs an elevated token; the logon trigger of the current user is registered like the C# Commandog does"
        );
        assert!(first.contains("Register-ScheduledTask -TaskPath '\\Sucrose\\' -TaskName 'Autorun for Sucrose'"));
        assert!(first.contains("New-ScheduledTaskTrigger -AtLogOn -User"));
        assert!(first.contains("-ExecutionTimeLimit ([TimeSpan]::Zero)"));
        assert!(first.contains("Sucrose.Launcher.exe"));
        assert!(
            first.contains(",@('General.json','RunStartup',3)"),
            "RunStartup 3 below Properties"
        );
    }

    #[test]
    fn every_app_step_pins_the_network_keys_first() {
        let names = names(true);
        for (file, step) in [
            ("1-classic.cmd", "1"),
            ("2-like-classic-updater.cmd", "2"),
            ("4-classic-again.cmd", "4"),
            ("5-install-window.cmd", "5"),
            ("7-update-trial.cmd", "7"),
            ("8-uninstall-window.cmd", "8"),
            ("9-silent-and-quiet.cmd", "9"),
            ("11-x86.cmd", "11"),
        ] {
            let text = script(file, &names);
            let pin = line_of(&text, PIN_CALL);
            for before in text.lines().take(pin) {
                let harmless = [
                    "@echo off",
                    "setlocal",
                    "rem ",
                    "set \"",
                    "if not exist \"%OUT%\"",
                    "echo ",
                ];
                assert!(
                    harmless.iter().any(|start| before.starts_with(start)),
                    "{file} (step {step}) runs {before:?} before pin.cmd"
                );
            }
            assert!(
                !text
                    .lines()
                    .take(pin)
                    .any(|line| line.contains("start ") || line.contains("Start-Process")),
                "{file}"
            );
        }
        let pin = pin_script();
        for key in [
            "'General.json','TelemetryData'",
            "'General.json','ExceptionData'",
            "'Hook.json','DiscordConnect'",
            "'Update.json','Auto'",
        ] {
            assert!(pin.contains(key), "{key}");
        }
        for key in [
            "@('General','TelemetryData',$false)",
            "@('General','ExceptionData',$false)",
            "@('Hook','DiscordConnect',$false)",
            "@('Update','Auto',$false)",
        ] {
            assert!(pin.contains(key), "{key}");
        }
        assert!(
            pin.contains("$j.Properties | Add-Member -NotePropertyName $e[1] -NotePropertyValue $e[2]"),
            "the C# keys are set below Properties, where the C# app and the migration read them: {pin}"
        );
        assert!(
            pin.contains("if(-not $j.Properties){ $j | Add-Member -NotePropertyName Properties"),
            "a file without Properties gets one"
        );
        assert!(
            !pin.contains("ConsentAnswered"),
            "pin.cmd leaves the consent answer alone"
        );
        // The Rust file is written only after its processes were stopped by path, the Portal before the service.
        let portal = index_of(&pin, "'sucrose-portal.exe','sucrose.exe'");
        let stop = index_of(&pin, "Stop-Process");
        let write = index_of(&pin, r"Sucrose\Setting\Sucrose.json");
        assert!(portal < stop && stop < write, "{pin}");
        assert!(!pin.contains("taskkill") && !pin.contains("/IM"), "never by image name");
    }

    #[test]
    fn the_record_steps_copy_the_logs() {
        let names = names(true);
        for (file, n) in [
            ("3-record.cmd", "3"),
            ("6-record.cmd", "6"),
            ("7-update-trial.cmd", "7"),
            ("10-record.cmd", "10"),
        ] {
            let text = script(file, &names);
            let copy = line_of(&text, r"Sucrose\Log\*.log");
            let copied = line_of(&text, r#"Log\copied.txt"#);
            let done = line_of(&text, "done.txt");
            assert!(
                copy < copied && copied < done,
                "{file}: the log copy and copied.txt come before done.txt"
            );
            assert!(
                text.contains(r"%OUT%\Log") && text.contains(&format!(r#"set "OUT=C:\Out\{n}""#)),
                "{file}"
            );
            assert!(text.contains("no log folder"), "{file}");
            assert!(
                !text
                    .lines()
                    .nth(copy)
                    .is_some_and(|line| line.trim_start().starts_with("if ")),
                "{file}: the copy is not inside a branch of its own"
            );
        }
        let text = script("7-update-trial.cmd", &names);
        let wait = index_of(&text, "TotalMinutes -lt 15");
        assert!(
            wait < index_of(&text, r"Sucrose\Log\*.log"),
            "the logs are copied after the wait, on both paths"
        );
        assert!(
            text.contains("-eq '26.11.22.2'") && text.contains("App\\files.json") || text.contains(r"App\files.json")
        );
        assert!(text.contains(r#"copy /y "%LOCALAPPDATA%\Sucrose\App\files.json" "%OUT%\files.json""#));
        assert!(text.contains("update not seen within 15 minutes"));
        assert!(text.contains("Start-Sleep -Seconds 2"), "checked every 2 s");
        assert!(
            text.contains("ping -n 16 127.0.0.1"),
            "15 s for the new service's start lines"
        );
        assert!(text.contains("serve-update --root C:\\Trial\\trial --port 8787"));
        assert!(text.contains("'Update','LimitValue',20") && text.contains("'Update','LimitType','Megabyte'"));
        assert!(
            index_of(&text, "measure.csv") < index_of(&text, "\" -s"),
            "the sampler runs before the package is installed"
        );
        let silent = names.trial_from_exe.clone();
        assert!(text.contains(&format!(r#"start /wait "" "C:\Trial\trial\from\{silent}" -s"#)));
        // The step ends by itself: no pause before the loop, and the sampler is stopped before the logs are copied.
        assert!(index_of(&text, "sampler.stop") < index_of(&text, r"Sucrose\Log\*.log"));
    }

    #[test]
    fn the_window_step_clears_the_consent_answer_then_runs_the_archive_exe_without_an_argument() {
        let names = names(false);
        let text = script("5-install-window.cmd", &names);
        let pin = line_of(&text, PIN_CALL);
        let portal = index_of(&text, "'sucrose-portal.exe','sucrose.exe'");
        let stop = index_of(&text, "Stop-Process");
        let write = index_of(&text, "ConsentAnswered -NotePropertyValue $false");
        let before = text.rfind("consent-before.txt").expect("the read-back is shown");
        let clear = index_of(&text, r#"del /q "%BUNDLE%\*""#);
        let copy = index_of(&text, &format!(r#"copy /y "C:\Trial\rust\{}""#, names.rust_7z));
        let magic = index_of(&text, "377abcaf271c00");
        let tar = index_of(&text, "tar -xf");
        let run = index_of(&text, &format!(r"Cache\Bundle\{}", names.rust_exe));
        assert!(text.lines().nth(pin).is_some());
        assert!(
            index_of(&text, PIN_CALL) < portal && portal < stop && stop < write && write < before,
            "{text}"
        );
        assert!(
            before < clear && clear < copy && copy < magic && magic < tar && tar < run,
            "{text}"
        );
        assert!(text.contains("Set-Content $o ('ConsentAnswered='+$r)") && text.contains("'no Sucrose.json'"));
        let start = text
            .lines()
            .find(|line| line.contains("Start-Process"))
            .expect("the installer start");
        assert!(start.contains(&names.rust_exe), "{start}");
        for flag in [" /s", " -s", "/silent", "-silent", "-ArgumentList"] {
            assert!(!start.contains(flag), "the windowed start has no {flag:?}: {start}");
        }
        assert!(start.contains("-PassThru"), "the process id goes to the sampler");
        assert!(
            text.contains("installer.pid") && text.contains("measure.csv"),
            "the sampler follows the installer"
        );
        assert!(text.contains("Automatic Error Reporting") && text.contains("Share Usage Statistics"));
        assert!(text.contains("ConvertTo-Json -Depth 32") && text.contains("UTF8Encoding $false"));
    }

    #[test]
    fn the_uninstall_steps_wait_for_the_temporary_copy_and_step_1_registers_the_logon_task() {
        let names = names(true);
        let first = script("1-classic.cmd", &names);
        assert!(first.contains("Register-ScheduledTask"), "{first}");
        assert!(
            first.contains(
                r#"schtasks /Query /TN "\Sucrose\Autorun for Sucrose" /V /FO LIST > "%OUT%\task-created.txt""#
            ),
            "step 1 records the task it registered right away"
        );
        let record = script("3-record.cmd", &names);
        assert!(
            record.contains(r#"/TN "\Sucrose\Sucrose.Service" /V /FO LIST"#),
            "the task query is verbose, so the record names what the task runs"
        );
        for file in ["8-uninstall-window.cmd", "9-silent-and-quiet.cmd"] {
            let text = script(file, &names);
            assert!(text.contains("Sucrose-Uninstall-*"), "{file}");
            assert!(
                line_of(&text, "Start-Process -FilePath $exe") == line_of(&text, "uninstall-copy-waited.txt"),
                "{file}: the wait is part of the same command as the start"
            );
        }
    }

    #[test]
    fn the_uninstall_steps_use_the_two_strings_of_the_uninstall_entry() {
        let names = names(true);
        let windowed = script("8-uninstall-window.cmd", &names);
        assert!(windowed.contains(").UninstallString;"));
        let quiet = script("9-silent-and-quiet.cmd", &names);
        assert!(quiet.contains(").QuietUninstallString;"));
        assert!(quiet.contains(&format!(r#"start /wait "" "C:\Trial\rust\{}" -s"#, names.rust_exe)));
        assert!(
            line_of(&quiet, "\" -s") < line_of(&quiet, ").QuietUninstallString;"),
            "install first, then the quiet uninstall"
        );
        for (text, file) in [(&windowed, "8"), (&quiet, "9")] {
            assert!(
                text.contains("Sucrose-Uninstall-*"),
                "step {file} waits for the temporary copy the uninstaller starts and ends with"
            );
            assert!(text.contains("uninstall-copy-waited.txt"), "step {file}");
        }
        let eleven = script("11-x86.cmd", &names);
        assert!(eleven.contains(&format!(
            r#"start /wait "" "C:\Trial\rust\{}" -s"#,
            names.x86_exe.clone().expect("x86")
        )));
        assert!(
            eleven.contains("0x14c") || eleven.contains("machine=0x"),
            "the machine type is recorded"
        );
    }

    #[test]
    fn a_missing_x86_package_is_said_by_step_11() {
        let text = script("11-x86.cmd", &names(false));
        assert!(
            text.contains(r#">"%OUT%\done.txt" echo no x86 package in the payload"#),
            "{text}"
        );
        assert!(!text.contains("start /wait"), "nothing is installed without a package");
    }

    #[test]
    fn every_powershell_line_is_one_quoted_command_without_percent_signs() {
        for (file, text) in all_scripts(&names(true)) {
            for line in text.lines().filter(|line| line.contains(PS_HEAD)) {
                let code = &line[line.find(PS_HEAD).expect("head") + PS_HEAD.len()..];
                assert!(code.starts_with(" \"") && code.ends_with('"'), "{file}: {line}");
                let inner = &code[2..code.len() - 1];
                assert!(!inner.contains('"') && !inner.contains('%'), "{file}: {line}");
                assert_eq!(
                    inner.matches('{').count(),
                    inner.matches('}').count(),
                    "{file}: unbalanced braces in {line}"
                );
                assert_eq!(
                    inner.matches('(').count(),
                    inner.matches(')').count(),
                    "{file}: unbalanced parentheses in {line}"
                );
                assert_eq!(
                    inner.matches('\'').count() % 2,
                    0,
                    "{file}: unbalanced single quotes in {line}"
                );
            }
            assert!(!text.contains("@N@"), "{file} still holds a placeholder");
        }
    }

    #[test]
    fn the_step_files_are_written_with_crlf_and_each_ends_with_a_done_file() {
        assert_eq!(crlf("a\nb\r\nc\n"), "a\r\nb\r\nc\r\n");
        for (file, text) in all_scripts(&names(true)) {
            if file.starts_with(|c: char| c.is_ascii_digit()) {
                assert!(text.contains("done.txt"), "{file}");
                assert!(text.trim_end().ends_with("pause"), "{file}");
            }
        }
    }

    #[test]
    fn the_rust_packages_are_found_in_subfolders_and_the_x86_one_is_optional() {
        let scratch = Scratch::new("sandbox-rust");
        let x64 = installer_name(ArchToken::X64, "26.11.22.1", Extension::Executable);
        let x64_7z = installer_name(ArchToken::X64, "26.11.22.1", Extension::Compressed);
        let older = installer_name(ArchToken::X64, "26.11.21.9", Extension::Executable);
        let arm = installer_name(ArchToken::Arm64, "26.11.22.1", Extension::Executable);
        fs::create_dir_all(scratch.0.join("artifact-a")).expect("folder");
        fs::create_dir_all(scratch.0.join("artifact-b")).expect("folder");
        for (folder, name) in [
            ("artifact-a", &x64),
            ("artifact-a", &x64_7z),
            ("artifact-b", &older),
            ("artifact-b", &arm),
        ] {
            fs::write(scratch.0.join(folder).join(name), b"x").expect("file");
        }
        fs::write(scratch.0.join("notes.txt"), b"x").expect("file");

        let found = find_rust_packages(&scratch.0).expect("found");
        assert_eq!(found.x64_exe, x64);
        assert_eq!(found.x64_7z, x64_7z);
        assert_eq!(
            found.x86_exe, None,
            "no x86 installer there, and an ARM64 one is not x86"
        );
        assert_eq!(
            found.files.len(),
            4,
            "every installer and archive is carried, nothing else"
        );

        let x86 = installer_name(ArchToken::X86, "26.11.22.1", Extension::Executable);
        fs::write(scratch.0.join("artifact-b").join(&x86), b"x").expect("file");
        assert_eq!(find_rust_packages(&scratch.0).expect("found").x86_exe, Some(x86));

        fs::remove_file(scratch.0.join("artifact-a").join(&x64_7z)).expect("remove");
        assert!(find_rust_packages(&scratch.0).is_err(), "the x64 archive is required");
        assert!(
            find_rust_packages(&scratch.0.join("nothing")).is_err(),
            "the x64 installer is required"
        );
    }

    #[test]
    fn the_signed_release_copy_wins_over_the_unsigned_stage_artifact() {
        let scratch = Scratch::new("sandbox-signed");
        let x64 = installer_name(ArchToken::X64, "26.11.22.1", Extension::Executable);
        let x64_7z = installer_name(ArchToken::X64, "26.11.22.1", Extension::Compressed);
        // Sorted order puts installer-x86_64 and installers-unsigned before installers-signed and release-x86_64.
        for (folder, bytes) in [
            ("installer-x86_64", &b"unsigned stage"[..]),
            ("installers-unsigned/x86_64", &b"unsigned stage"[..]),
            ("installers-signed/x86_64", &b"signed copy"[..]),
            ("release-x86_64", &b"release asset"[..]),
        ] {
            let dir = scratch.0.join(folder);
            fs::create_dir_all(&dir).expect("folder");
            fs::write(dir.join(&x64), bytes).expect("file");
        }
        fs::write(scratch.0.join("release-x86_64").join(&x64_7z), b"x").expect("file");

        let found = find_rust_packages(&scratch.0).expect("found");
        let (_, path) = found.files.iter().find(|(name, _)| *name == x64).expect("carried");
        assert_eq!(fs::read(path).expect("read"), b"release asset", "{}", path.display());

        fs::remove_dir_all(scratch.0.join("release-x86_64")).expect("remove");
        fs::create_dir_all(scratch.0.join("release-x86_64")).expect("folder");
        fs::write(scratch.0.join("release-x86_64").join(&x64_7z), b"x").expect("file");
        let found = find_rust_packages(&scratch.0).expect("found");
        let (_, path) = found.files.iter().find(|(name, _)| *name == x64).expect("carried");
        assert_eq!(
            fs::read(path).expect("read"),
            b"signed copy",
            "a \"signed\" folder beats the stage artifacts: {}",
            path.display()
        );
        assert_eq!(
            package_rank(&scratch.0, &scratch.0.join("installers-unsigned/x86_64/a.exe")),
            2
        );
    }

    #[test]
    fn the_arguments_name_the_one_trial_and_the_packages() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let parsed = parse_args(&args(&[
            "--trial",
            "round-e",
            "--packages",
            "p",
            "--arch",
            "x64",
            "--rebuild",
        ]))
        .expect("parses");
        assert_eq!(parsed.packages, PathBuf::from("p"));
        assert!(parsed.rebuild);
        assert!(parse_args(&args(&["--packages", "p"])).is_err(), "the trial is named");
        assert!(parse_args(&args(&["--trial", "other", "--packages", "p"])).is_err());
        assert!(
            parse_args(&args(&["--trial", "round-e"])).is_err(),
            "the packages are named"
        );
        assert!(parse_args(&args(&["--trial", "round-e", "--packages", "p", "--arch", "ARM64"])).is_err());
        let order: Vec<&str> = [TRIAL_FROM, TRIAL_TO, CLASSIC_RELEASE].to_vec();
        let versions: Vec<LegacyVersion> = order
            .iter()
            .map(|text| LegacyVersion::from_four_parts(text).expect("version"))
            .collect();
        assert!(
            versions[1] > versions[0] && versions[0] > versions[2],
            "the update goes from N to a newer N+1, above the C# release"
        );
    }

    // ---- the early trial of Round F (05-113) ----

    /// A scratch folder of this process under target/, removed on drop.
    struct TargetScratch(PathBuf);

    impl TargetScratch {
        fn new(name: &str) -> Self {
            let path = target_dir()
                .join("xtask-scratch")
                .join(format!("sandbox-early-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create scratch folder");
            Self(path)
        }
    }

    impl Drop for TargetScratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Writes a fake app folder and a fake media folder under `scratch` and generates the early trial from them.
    fn early_trial(scratch: &TargetScratch) -> PathBuf {
        let app = scratch.0.join("app");
        let media = scratch.0.join("media");
        fs::create_dir_all(&app).expect("app folder");
        fs::create_dir_all(&media).expect("media folder");
        for (name, _) in EARLY_APP_FILES {
            // A program that imports nothing but a Windows library, so the generator's runtime check passes it.
            fs::write(app.join(name), pe_imports::tests::image(true, &["kernel32.dll"])).expect("an app file");
        }
        for name in EARLY_MEDIA {
            fs::write(media.join(name), format!("fake {name}")).expect("a medium");
        }
        let root = scratch.0.join("trial");
        generate_early(&app, &media, &root).expect("the early trial is written");
        root
    }

    /// The text of one step file, with LF line ends.
    fn early_text(root: &Path, file: &str) -> String {
        let bytes = fs::read(root.join("payload").join("steps").join(file)).expect("a step file");
        let text = String::from_utf8(bytes).expect("text");
        assert!(
            text.contains("\r\n") && !text.replace("\r\n", "").contains('\n'),
            "{file} is CRLF"
        );
        text.replace("\r\n", "\n")
    }

    const EARLY_STEP_FILES: [&str; 6] = [
        "1-prep.cmd",
        "2-video.cmd",
        "3-gif.cmd",
        "4-sound.cmd",
        "5-off.cmd",
        "6-record.cmd",
    ];

    /// The line of `text` that holds `needle` first (panics when none does).
    fn early_line(text: &str, needle: &str) -> usize {
        text.lines()
            .position(|line| line.contains(needle))
            .unwrap_or_else(|| panic!("no line holds {needle:?} in:\n{text}"))
    }

    #[test]
    fn the_round_f_early_layout_has_the_files_05_114_uses() {
        let scratch = TargetScratch::new("layout");
        let root = early_trial(&scratch);
        assert!(root.join("round-f-early.wsb").is_file());
        let payload = root.join("payload");
        for relative in [
            r"app\sucrose-elevate.exe",
            r"app\sucrose_lockscreen.dll",
            r"tools\xtask.exe",
            r"media\h264.mp4",
            r"media\tone.avi",
            r"media\anim.gif",
            "SHA256SUMS.txt",
        ] {
            // The names are the payload paths as the Sandbox sees them; join their parts so the check runs on every host OS.
            let file = relative.split('\\').fold(payload.clone(), |path, part| path.join(part));
            assert!(file.is_file(), "{relative} is in the payload");
        }
        let out = root.join("out");
        assert!(out.is_dir(), "the out folder exists");
        assert_eq!(fs::read_dir(&out).expect("out").count(), 0, "and is empty");

        // SHA256SUMS.txt lists the app, the tools and the media with their real hashes, not the step files.
        let sums = fs::read_to_string(payload.join("SHA256SUMS.txt")).expect("sums");
        assert_eq!(sums.lines().count(), 6, "{sums}");
        for (hash_and_name, expected) in sums.lines().zip([
            r"app\sucrose-elevate.exe",
            r"app\sucrose_lockscreen.dll",
            r"tools\xtask.exe",
            r"media\h264.mp4",
            r"media\tone.avi",
            r"media\anim.gif",
        ]) {
            let (hash, name) = hash_and_name.split_once(" *").expect("hash *name");
            assert_eq!(name, expected);
            let file = expected.split('\\').fold(payload.clone(), |path, part| path.join(part));
            assert_eq!(hash, sha256_of(&file).expect("hash"), "{name}");
            assert_eq!(hash.len(), 64);
        }

        let steps = payload.join("steps");
        let mut found: Vec<String> = fs::read_dir(&steps)
            .expect("steps")
            .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        assert_eq!(found, EARLY_STEP_FILES, "exactly the six step files");
        for (index, file) in EARLY_STEP_FILES.iter().enumerate() {
            let n = index + 1;
            let text = early_text(&root, file);
            let done = format!(r#" > "C:\Out\{n}\done.txt""#);
            let done_line = early_line(&text, &done);
            let last_write = text
                .lines()
                .enumerate()
                .filter(|(_, line)| {
                    line.contains(&format!(r"C:\Out\{n}\")) && !line.starts_with("echo ") && !line.starts_with("rem ")
                })
                .map(|(at, _)| at)
                .max()
                .expect("a write");
            assert_eq!(done_line, last_write, "{file}: done.txt is the last thing written");
            assert!(text.trim_end().ends_with("pause"), "{file}");
            assert!(!text.contains("@N@"), "{file}");
        }
        // The lock steps: the exact writer line before the lock, the copy of the log after it.
        for n in 2..=5 {
            let text = early_text(&root, EARLY_STEP_FILES[n - 1]);
            let writer = format!(
                r#"if exist "C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log" (for %%A in ("C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log") do (echo %%~zA)> "C:\Out\{n}\log-before.txt") else ((echo 0)> "C:\Out\{n}\log-before.txt")"#
            );
            assert!(
                text.lines().any(|line| line == writer),
                "step {n} holds the exact writer line"
            );
            let lock = early_line(&text, "LockWorkStation");
            assert!(
                early_line(&text, "log-before.txt") < lock,
                "step {n}: the length comes before the lock"
            );
            let copy = early_line(
                &text,
                &format!(r#"copy /y "C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log" "C:\Out\{n}\""#),
            );
            assert!(copy > lock, "step {n}: the log is copied after the lock");
        }
    }

    #[test]
    fn the_round_f_early_steps_lock_only_inside_the_sandbox_and_record_every_lock() {
        let scratch = TargetScratch::new("steps");
        let root = early_trial(&scratch);
        let lock_line = "rundll32.exe user32.dll,LockWorkStation";
        // (step, medium, fit, sound)
        let applies = [
            (2, "h264.mp4", "cover", false),
            (3, "anim.gif", "fit", false),
            (4, "tone.avi", "cover", true),
        ];
        for n in 2..=5 {
            let text = early_text(&root, EARLY_STEP_FILES[n - 1]);
            assert_eq!(
                text.lines()
                    .filter(|line| line.contains("LockWorkStation"))
                    .collect::<Vec<_>>(),
                [lock_line],
                "step {n} locks once, with rundll32"
            );
            let start = early_line(&text, "$w -lt 60");
            let end = early_line(&text, "$w -lt 1800");
            let lock = early_line(&text, "LockWorkStation");
            let log_copy = early_line(
                &text,
                &format!(r#"copy /y "C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log" "C:\Out\{n}\""#),
            );
            let status_copy = early_line(&text, &format!(r#"LockScreen\Status.json" "C:\Out\{n}\""#));
            assert!(
                lock < start && start < end && end < log_copy && log_copy < status_copy,
                "step {n}: lock, LogonUI start (30 s), LogonUI end (15 min), then the copies: {text}"
            );
            assert!(text.contains("Watch the lock screen for 10 seconds") && text.contains("Sucrose-F1!"));
            assert!(text.contains("ping -n 6 127.0.0.1"), "a 5 s countdown");
            assert!(
                text.contains(r#"if not exist "C:\Out\1\done.txt" goto :needprep"#),
                "step 1 comes first"
            );
            // Only the three roots, the way the lock steps are written.
            for (at, _) in text.match_indices(r"C:\") {
                let rest = &text[at..];
                assert!(
                    [r"C:\Trial", r"C:\Out", r"C:\Program Files\Sucrose"]
                        .iter()
                        .any(|root| rest.starts_with(root)),
                    "step {n} names a path outside the three roots: {}",
                    &rest[..rest.len().min(60)]
                );
            }
            if let Some((_, medium, fit, sound)) = applies.iter().find(|apply| apply.0 == n) {
                let apply = text
                    .lines()
                    .find(|line| line.contains("lockscreen apply"))
                    .unwrap_or_else(|| panic!("step {n} runs apply"));
                assert!(
                    apply.starts_with(r#""C:\Trial\tools\xtask.exe" lockscreen apply "#),
                    "{apply}"
                );
                assert!(
                    apply.contains(r#"--helper "C:\Trial\app\sucrose-elevate.exe""#),
                    "{apply}"
                );
                assert!(
                    apply.contains(&format!(r#"--medium "C:\Trial\media\{medium}""#)),
                    "{apply}"
                );
                assert!(apply.contains(&format!("--fit {fit} ")), "{apply}");
                assert_eq!(apply.contains("--unmute"), *sound, "{apply}");
                assert!(!text.contains("lockscreen remove"));
            } else {
                assert!(text.contains(
                    r#""C:\Trial\tools\xtask.exe" lockscreen remove --helper "C:\Trial\app\sucrose-elevate.exe""#
                ));
                assert!(!text.contains("lockscreen apply"));
            }
        }
        for n in [1, 6] {
            let text = early_text(&root, EARLY_STEP_FILES[n - 1]);
            assert!(!text.contains("LockWorkStation"), "step {n} does not lock");
        }
        // Step 1: the hashes, the password and the status before; step 6: the records of the whole run.
        let prep = early_text(&root, EARLY_STEP_FILES[0]);
        assert!(early_line(&prep, "Get-FileHash") < early_line(&prep, "net user WDAGUtilityAccount Sucrose-F1!"));
        assert!(early_line(&prep, "net user") < early_line(&prep, "lockscreen status"));
        let record = early_text(&root, EARLY_STEP_FILES[5]);
        for needle in [
            r"{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}",
            r"Credential Providers",
            r#"dir /s /b "C:\Program Files\Sucrose""#,
            "Get-WinEvent",
            "LogonUI|sucrose_lockscreen",
            r"Microsoft\Windows\WER",
            r#"copy /y "C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log""#,
            r#"copy /y "C:\Program Files\Sucrose\LockScreen\Status.json""#,
            r#">"C:\Out\sampler.stop" echo stop"#,
        ] {
            assert!(record.contains(needle), "step 6 holds {needle}");
        }
        // Every PowerShell line is one quoted command without a quote or a percent sign inside.
        for file in EARLY_STEP_FILES {
            let text = early_text(&root, file);
            for line in text.lines().filter(|line| line.contains(PS_HEAD)) {
                let code = line.split_once(&format!("{PS_HEAD} \"")).expect("the head").1;
                let code = code
                    .strip_suffix('"')
                    .unwrap_or_else(|| panic!("{file}: unquoted end: {line}"));
                assert!(!code.contains('"') && !code.contains('%'), "{file}: {line}");
                assert_eq!(code.matches('\'').count() % 2, 0, "{file}: unbalanced quotes in {line}");
            }
        }
    }

    #[test]
    fn the_round_f_early_prep_elevates_itself_and_every_lock_step_records_the_provider_keys() {
        let scratch = TargetScratch::new("elevate");
        let root = early_trial(&scratch);
        // Step 1 works for a plain double-click: net user first, then once through a UAC prompt, and only then the refusal.
        let prep = early_text(&root, "1-prep.cmd");
        let first = early_line(
            &prep,
            r#"net user WDAGUtilityAccount Sucrose-F1! > "C:\Out\1\net-user.txt" 2>&1"#,
        );
        assert_eq!(prep.lines().nth(first + 1), Some("set RC=%ERRORLEVEL%"));
        assert_eq!(prep.lines().nth(first + 2), Some(r#"if not "%RC%"=="0" goto :elevate"#));
        let elevate = early_line(&prep, ":elevate");
        let asked = early_line(&prep, "-Verb RunAs -Wait -PassThru");
        assert!(elevate < asked && asked < early_line(&prep, ":needadmin"), "{prep}");
        let ask = prep.lines().nth(asked).expect("the prompt line");
        assert!(
            ask.contains("net user WDAGUtilityAccount Sucrose-F1! > C:\\Out\\1\\net-user.txt 2>&1")
                && ask.ends_with("exit $p.ExitCode\""),
            "{ask}"
        );
        assert_eq!(prep.lines().nth(asked + 1), Some("set RC=%ERRORLEVEL%"));
        assert_eq!(
            prep.lines().nth(asked + 2),
            Some(r#"if not "%RC%"=="0" goto :needadmin"#)
        );
        assert_eq!(prep.lines().nth(asked + 3), Some("goto :passwordset"));
        assert!(early_line(&prep, ":passwordset") < early_line(&prep, "The password of this Sandbox user"));
        assert!(
            !prep.contains("Run as administrator"),
            "no manual elevation is asked for"
        );
        // Every lock step records, after its lock, whether each provider key is still there and that it looked.
        for n in 2..=5 {
            let text = early_text(&root, EARLY_STEP_FILES[n - 1]);
            let lock = early_line(&text, "LockWorkStation");
            for (key, marker) in [
                (
                    r"HKLM\SOFTWARE\Classes\CLSID\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}",
                    "provider-class-present.txt",
                ),
                (
                    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\Credential Providers\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}",
                    "provider-list-present.txt",
                ),
            ] {
                let expected = format!(r#"reg query "{key}" /reg:64 >nul 2>&1 && >"C:\Out\{n}\{marker}" echo present"#);
                let line = early_line(&text, "reg query");
                let line = text.lines().skip(line).position(|l| l == expected).map(|at| at + line);
                let line = line.unwrap_or_else(|| panic!("step {n} holds {expected}"));
                assert!(line > lock, "step {n}: the keys are read after the lock");
                assert!(
                    text.lines().any(|l| l == format!(r#"del "C:\Out\{n}\{marker}" 2>nul"#)),
                    "step {n}: an old marker is removed first"
                );
            }
            let checked = format!(r#">"C:\Out\{n}\provider-checked.txt" echo checked"#);
            assert!(early_line(&text, &checked) > lock, "step {n}");
        }
    }

    #[test]
    fn a_program_that_imports_the_vc_runtime_is_refused_by_name_and_nothing_is_written() {
        for runtime in ["VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "MSVCP140.dll"] {
            let scratch = TargetScratch::new("vcruntime");
            let app = scratch.0.join("app");
            let media = scratch.0.join("media");
            fs::create_dir_all(&app).expect("app folder");
            fs::create_dir_all(&media).expect("media folder");
            for (name, _) in EARLY_APP_FILES {
                let imports: &[&str] = if name == "xtask.exe" {
                    &["kernel32.dll", runtime]
                } else {
                    &["kernel32.dll"]
                };
                fs::write(app.join(name), pe_imports::tests::image(true, imports)).expect("an app file");
            }
            for name in EARLY_MEDIA {
                fs::write(media.join(name), format!("fake {name}")).expect("a medium");
            }
            let root = scratch.0.join("trial");
            let error = generate_early(&app, &media, &root).expect_err("the runtime import is refused");
            assert!(
                (error.contains(r"tools\xtask.exe") || error.contains("tools/xtask.exe"))
                    && error.contains(runtime)
                    && error.contains("static runtime"),
                "{error}"
            );
            assert!(!root.exists(), "nothing is written when a program is refused: {error}");
        }
        // A file that is no PE image is refused too (a text file named .exe would only fail inside the Sandbox).
        let scratch = TargetScratch::new("notpe");
        let app = scratch.0.join("app");
        let media = scratch.0.join("media");
        fs::create_dir_all(&app).expect("app folder");
        fs::create_dir_all(&media).expect("media folder");
        for (name, _) in EARLY_APP_FILES {
            fs::write(app.join(name), b"not a program").expect("an app file");
        }
        for name in EARLY_MEDIA {
            fs::write(media.join(name), b"x").expect("a medium");
        }
        let error = generate_early(&app, &media, &scratch.0.join("trial")).expect_err("not a PE image");
        assert!(error.contains("not a readable program"), "{error}");
    }

    #[test]
    fn a_failed_apply_or_remove_stops_a_lock_step_before_the_countdown_and_the_lock() {
        let scratch = TargetScratch::new("failed");
        let root = early_trial(&scratch);
        for n in 2..=5 {
            let text = early_text(&root, EARLY_STEP_FILES[n - 1]);
            // The exit code is read into RC and compared as text; `if errorlevel 1` is false for a negative NTSTATUS such as
            // 0xC0000135 (-1073741515), which is what let run 1 lock the Sandbox after xtask.exe could not start.
            assert!(!text.contains("if errorlevel 1 goto :failed"), "step {n}");
            let call = early_line(&text, "lockscreen ");
            assert_eq!(text.lines().nth(call + 1), Some("set RC=%ERRORLEVEL%"), "step {n}");
            assert_eq!(
                text.lines().nth(call + 2).map(str::to_owned),
                Some(format!(r#">"C:\Out\{n}\exitcode.txt" echo %RC%"#)),
                "step {n}"
            );
            assert_eq!(
                text.lines().nth(call + 3),
                Some(r#"if not "%RC%"=="0" goto :failed"#),
                "step {n}"
            );
            // Everything that counts down, locks or waits for LogonUI comes after that jump.
            for later in ["ping -n 6", "LockWorkStation", "$w -lt 60", "log-before.txt"] {
                assert!(
                    early_line(&text, later) > call + 3,
                    "step {n}: {later} comes after the check"
                );
            }
            // The failed path says so, ends in the finish block and writes done.txt as "failed" with the exit code.
            let failed = text
                .lines()
                .position(|line| line == ":failed")
                .expect("the failed label");
            assert_eq!(text.lines().nth(failed + 1), Some("set STATE=failed"));
            assert!(
                text.lines()
                    .nth(failed + 2)
                    .is_some_and(|line| line.contains("NOT locked") && line.contains("%RC%"))
            );
            assert_eq!(
                text.lines().nth(failed + 3),
                Some(":finish"),
                "step {n}: the failed block falls into the finish"
            );
            assert!(
                text.lines().any(|line| line
                    == format!(r#"(echo %STATE%& echo exit code %RC%& echo %DATE% %TIME%) > "C:\Out\{n}\done.txt""#)),
                "step {n}"
            );
            assert!(text.lines().any(|line| line == "set STATE=done") && text.lines().any(|line| line == "set RC=0"));
        }
        // Step 1 stops, without done.txt (steps 2 to 5 refuse to run without it), when net user or the client fails.
        let prep = early_text(&root, "1-prep.cmd");
        for target in [":elevate", ":needadmin", ":xtaskfailed"] {
            assert!(
                prep.contains(&format!(r#"if not "%RC%"=="0" goto {target}"#)),
                "{target}"
            );
        }
        assert!(
            !prep.contains("if errorlevel"),
            "every exit code of step 1 is compared as text"
        );
        let failed = prep.lines().position(|line| line == ":xtaskfailed").expect("the label");
        assert!(prep.lines().skip(failed).take(4).any(|line| line == "exit /b 1"));
        assert!(
            early_line(&prep, "status-exit.txt") < early_line(&prep, "sampler.csv"),
            "the client is checked before the sampler"
        );
        assert!(prep.contains(r#">"C:\Out\1\net-user-exit.txt" echo %RC%"#));
    }

    #[test]
    fn the_round_f_early_wsb_has_networking_off_and_a_read_only_payload() {
        let text = early_wsb(r"H:\x\payload", r"H:\x\out");
        assert!(text.contains("<Networking>Disable</Networking>"), "{text}");
        assert!(!text.contains("Enable"), "{text}");
        assert!(
            text.contains("<HostFolder>H:\\x\\payload</HostFolder>\n      <SandboxFolder>C:\\Trial</SandboxFolder>\n      <ReadOnly>true</ReadOnly>"),
            "{text}"
        );
        assert!(
            text.contains("<HostFolder>H:\\x\\out</HostFolder>\n      <SandboxFolder>C:\\Out</SandboxFolder>\n      <ReadOnly>false</ReadOnly>"),
            "{text}"
        );
        assert!(!text.contains("LogonCommand"), "nothing runs by itself in the Sandbox");
        // The written file maps the real folders of the generated trial.
        let scratch = TargetScratch::new("wsb");
        let root = early_trial(&scratch);
        let written = fs::read_to_string(root.join("round-f-early.wsb")).expect("the .wsb");
        let payload = std::path::absolute(root.join("payload")).expect("absolute");
        assert!(
            written.contains(&format!(
                "<HostFolder>{}</HostFolder>",
                payload.display().to_string().trim_start_matches(r"\\?\")
            )),
            "{written}"
        );
    }

    #[test]
    fn the_trial_sampler_samples_logonui_and_every_sucrose_process_into_one_file() {
        let mut start = Script::default();
        trial_sampler_start(&mut start);
        let text = start.text();
        assert!(text.contains("'LogonUI'") && text.contains("'sucrose*'"), "{text}");
        assert!(text.contains(r"C:\Out\sampler.csv"), "{text}");
        assert!(text.contains(r"C:\Out\sampler.stop"), "{text}");
        assert!(text.contains("Start-Sleep -Milliseconds 500"), "every 500 ms");
        assert!(text.contains("time,pid,name,working_set,private_bytes,cpu_seconds"));
        assert!(
            text.contains("WorkingSet64")
                && text.contains("PrivateMemorySize64")
                && text.contains("TotalProcessorTime")
        );
        assert!(
            text.starts_with(r#"del "C:\Out\sampler.stop""#),
            "an old stop file is removed first"
        );
        assert!(
            text.contains("start \"\" /min powershell"),
            "a minimized window that outlives the step"
        );
        // Step 1 starts it, step 6 stops it, and no step in between does.
        let scratch = TargetScratch::new("sampler");
        let root = early_trial(&scratch);
        assert!(early_text(&root, "1-prep.cmd").contains("sampler.csv"));
        assert!(early_text(&root, "6-record.cmd").contains(r#">"C:\Out\sampler.stop" echo stop"#));
        for file in &EARLY_STEP_FILES[1..5] {
            assert!(!early_text(&root, file).contains("sampler"), "{file}");
        }
    }

    #[test]
    fn the_round_f_early_arguments_and_missing_files_are_named() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let parsed = parse_args(&args(&["--trial", "round-f-early", "--app", "a", "--media", "m"])).expect("parses");
        assert_eq!(
            (parsed.trial, parsed.app, parsed.media),
            (Trial::RoundFEarly, PathBuf::from("a"), PathBuf::from("m"))
        );
        assert!(
            parse_args(&args(&["--trial", "round-f-early", "--app", "a"])).is_err(),
            "--media is required"
        );
        assert!(
            parse_args(&args(&["--trial", "round-f-early", "--media", "m"])).is_err(),
            "--app is required"
        );
        assert!(
            parse_args(&args(&[
                "--trial",
                "round-f-early",
                "--app",
                "a",
                "--media",
                "m",
                "--packages",
                "p"
            ]))
            .is_err(),
            "the packages belong to round-e"
        );
        assert!(parse_args(&args(&["--trial", "round-e", "--packages", "p", "--app", "a"])).is_err());
        assert_eq!(
            parse_args(&args(&["--trial", "round-e", "--packages", "p"]))
                .expect("round-e")
                .trial,
            Trial::RoundE
        );

        let scratch = TargetScratch::new("missing");
        let app = scratch.0.join("app");
        let media = scratch.0.join("media");
        fs::create_dir_all(&app).expect("app");
        fs::create_dir_all(&media).expect("media");
        let root = scratch.0.join("trial");
        let error = generate_early(&app, &media, &root).expect_err("no app files");
        assert!(
            error.contains("sucrose-elevate.exe") && error.contains("--app"),
            "{error}"
        );
        for (name, _) in EARLY_APP_FILES {
            fs::write(app.join(name), pe_imports::tests::image(true, &["kernel32.dll"])).expect("an app file");
        }
        let error = generate_early(&app, &media, &root).expect_err("no media");
        assert!(error.contains("h264.mp4") && error.contains("--media"), "{error}");
        assert!(
            !root.join("payload").exists(),
            "nothing is written before every file is there"
        );
    }

    // ---- the final trial of Round F (05-121) ----

    const FINAL_STEP_FILES: [&str; 9] = [
        "1-prep.cmd",
        "2-lock.cmd",
        "3-lock.cmd",
        "4-lock.cmd",
        "5-lock.cmd",
        "6-still.cmd",
        "6-lock.cmd",
        "7-uninstall.cmd",
        "8-record.cmd",
    ];

    /// (step number, the file that marks it finished) of each step file.
    fn final_marker(file: &str) -> (u32, &'static str) {
        let n: u32 = file[..1].parse().expect("a step number");
        (n, if file == "6-still.cmd" { "still.txt" } else { "done.txt" })
    }

    /// A fake package folder, scratch library and development client under `scratch`, and the final trial generated from them.
    fn final_inputs(scratch: &TargetScratch) -> (PathBuf, PathBuf, PathBuf) {
        let packages = scratch.0.join("packages");
        let library = scratch.0.join("library");
        fs::create_dir_all(&packages).expect("packages");
        let exe = installer_name(ArchToken::X64, "26.12.17.0", Extension::Executable);
        let archive = installer_name(ArchToken::X64, "26.12.17.0", Extension::Compressed);
        fs::write(packages.join(&exe), pe_imports::tests::image(true, &["kernel32.dll"])).expect("installer");
        fs::write(packages.join(&archive), b"archive").expect("archive");
        fs::create_dir_all(library.join("Setting")).expect("setting");
        fs::write(library.join("Setting").join("Sucrose.json"), b"{}").expect("settings");
        for theme in FINAL_THEMES {
            let folder = library.join("Library").join(theme);
            fs::create_dir_all(&folder).expect("theme");
            fs::write(folder.join("SucroseInfo.json"), format!("{{\"theme\":\"{theme}\"}}")).expect("info");
        }
        let xtask = scratch.0.join("xtask.exe");
        fs::write(&xtask, pe_imports::tests::image(true, &["kernel32.dll"])).expect("xtask");
        (packages, library, xtask)
    }

    fn final_trial(scratch: &TargetScratch) -> PathBuf {
        let (packages, library, xtask) = final_inputs(scratch);
        let root = scratch.0.join("trial");
        generate_final(&packages, &library, &xtask, &root).expect("the final trial is written");
        root
    }

    #[test]
    fn the_round_f_layout_has_the_files_05_122_uses() {
        let scratch = TargetScratch::new("final-layout");
        let root = final_trial(&scratch);
        assert!(root.join("round-f.wsb").is_file());
        let payload = root.join("payload");
        let installer = installer_name(ArchToken::X64, "26.12.17.0", Extension::Executable);
        let mut expected: Vec<(PathBuf, String)> = vec![
            (payload.join("rust").join(&installer), format!(r"rust\{installer}")),
            (payload.join("tools").join("xtask.exe"), r"tools\xtask.exe".to_owned()),
            (
                payload.join("library").join("Setting").join("Sucrose.json"),
                r"library\Setting\Sucrose.json".to_owned(),
            ),
        ];
        for theme in ["gif-anim", "tone-video", "video-file"] {
            expected.push((
                payload
                    .join("library")
                    .join("Library")
                    .join(theme)
                    .join("SucroseInfo.json"),
                format!(r"library\Library\{theme}\SucroseInfo.json"),
            ));
        }
        for (path, name) in &expected {
            assert!(path.is_file(), "{name} is in the payload");
        }
        assert!(
            !payload
                .join("rust")
                .join(installer_name(ArchToken::X64, "26.12.17.0", Extension::Compressed))
                .exists(),
            "only the installer of the package is carried"
        );
        let out = root.join("out");
        assert!(
            out.is_dir() && fs::read_dir(&out).expect("out").count() == 0,
            "an empty out folder"
        );

        // SHA256SUMS.txt lists the installer, the client and every library file with their real hashes, never a step file.
        let sums = fs::read_to_string(payload.join("SHA256SUMS.txt")).expect("sums");
        assert_eq!(sums.lines().count(), expected.len(), "{sums}");
        for line in sums.lines() {
            let (hash, listed) = line.split_once(" *").expect("hash *name");
            let (path, name) = expected
                .iter()
                .find(|(_, name)| name == listed)
                .unwrap_or_else(|| panic!("{listed} is not expected"));
            assert_eq!(hash, sha256_of(path).expect("hash"), "{name}");
        }

        let mut found: Vec<String> = fs::read_dir(payload.join("steps"))
            .expect("steps")
            .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        let mut wanted: Vec<String> = FINAL_STEP_FILES.iter().map(|name| (*name).to_owned()).collect();
        wanted.sort();
        assert_eq!(found, wanted, "exactly the nine step files");

        for file in FINAL_STEP_FILES {
            let (n, marker) = final_marker(file);
            let text = early_text(&root, file);
            let done = format!(r#" > "C:\Out\{n}\{marker}""#);
            let done_line = early_line(&text, &done);
            let last_write = text
                .lines()
                .enumerate()
                .filter(|(_, line)| {
                    line.contains(&format!(r"C:\Out\{n}\")) && !line.starts_with("echo ") && !line.starts_with("rem ")
                })
                .map(|(at, _)| at)
                .max()
                .expect("a write");
            assert_eq!(done_line, last_write, "{file}: {marker} is the last thing written");
            assert!(text.trim_end().ends_with("pause"), "{file}");
            assert!(!text.contains("@N@"), "{file}");
            assert!(
                text.contains(&format!(r"C:\Out\{n}\started.txt")) || file == "6-still.cmd",
                "{file}: its start time"
            );
        }
        // Each lock step: the exact writer line before the lock (its own n), the log copy after it.
        for file in ["2-lock.cmd", "3-lock.cmd", "4-lock.cmd", "5-lock.cmd", "6-lock.cmd"] {
            let (n, _) = final_marker(file);
            let text = early_text(&root, file);
            let writer = format!(
                r#"if exist "C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log" (for %%A in ("C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log") do (echo %%~zA)> "C:\Out\{n}\log-before.txt") else ((echo 0)> "C:\Out\{n}\log-before.txt")"#
            );
            assert!(
                text.lines().any(|line| line == writer),
                "{file} holds the exact writer line"
            );
            let lock = early_line(&text, "LockWorkStation");
            assert!(early_line(&text, "log-before.txt") < lock, "{file}");
            let copy = early_line(
                &text,
                &format!(r#"copy /y "C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log" "C:\Out\{n}\""#),
            );
            let status = early_line(&text, &format!(r#"LockScreen\Status.json" "C:\Out\{n}\""#));
            assert!(copy > lock && status > copy, "{file}: the copies come after the lock");
            assert!(
                text.contains(r"ping -n 6 127.0.0.1"),
                "{file}: a 5 s countdown before the lock"
            );
            assert!(!text.contains("sampler"), "{file} leaves the sampler alone");
        }
        // The sampler starts in step 1 and stops in step 8.
        assert!(early_text(&root, "1-prep.cmd").contains(r"C:\Out\sampler.csv"));
        assert!(early_text(&root, "8-record.cmd").contains(r#">"C:\Out\sampler.stop" echo stop"#));
    }

    #[test]
    fn the_round_f_steps_record_before_every_lock_and_lock_only_inside_the_sandbox() {
        let scratch = TargetScratch::new("final-steps");
        let root = final_trial(&scratch);
        let lock_line = "rundll32.exe user32.dll,LockWorkStation";
        for file in FINAL_STEP_FILES {
            let (n, _) = final_marker(file);
            let text = early_text(&root, file);
            assert!(text.contains("meant for Windows Sandbox only"), "{file}");
            let locks: Vec<&str> = text.lines().filter(|line| line.contains("LockWorkStation")).collect();
            if file.ends_with("-lock.cmd") {
                assert_eq!(locks, [lock_line], "{file} locks once, with rundll32");
                let need = early_line(&text, r#"findstr /x /c:"done" "C:\Out\1\done.txt""#);
                assert_eq!(text.lines().nth(need + 1), Some("set RC=%ERRORLEVEL%"), "{file}");
                assert_eq!(
                    text.lines().nth(need + 2),
                    Some(r#"if not "%RC%"=="0" goto :needprep"#),
                    "{file}"
                );
                let recorded = early_line(&text, &format!(r#">"C:\Out\{n}\apply-recorded.txt" echo recorded"#));
                let writer = early_line(&text, "log-before.txt");
                let lock = early_line(&text, "LockWorkStation");
                let start = early_line(&text, "$w -lt 60");
                let end = early_line(&text, "$w -lt 1800");
                let log_copy = early_line(
                    &text,
                    &format!(r#"copy /y "C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log" "C:\Out\{n}\""#),
                );
                assert!(
                    need < recorded
                        && recorded < writer
                        && writer < lock
                        && lock < start
                        && start < end
                        && end < log_copy,
                    "{file}: need step 1, record the Apply, the log length, lock, LogonUI start (30 s), LogonUI end (15 min), then the copies"
                );
                // What the Apply left: the keys, the folder, Config.json, Status.json and the service log, each before the length.
                for needle in [
                    r"HKLM\SOFTWARE\Classes\CLSID\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}",
                    r"Credential Providers\{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}",
                    r#"apply-folder-present.txt" echo present"#,
                    r#""C:\Out\"#,
                    r"Config-before.json",
                    r"Status-before.json",
                    r#"copy /y "%APPDATA%\Sucrose\Log\*.log""#,
                ] {
                    assert!(
                        early_line(&text, needle) < writer,
                        "{file}: {needle} is read before the length"
                    );
                }
                assert!(
                    early_line(&text, "locked-at.txt") < lock && early_line(&text, "unlocked-at.txt") > end,
                    "{file}"
                );
                assert!(text.contains("Sucrose-F1!") && text.contains("Watch the lock screen for 10 seconds"));
                for marker in FINAL_MARKERS {
                    assert!(
                        text.lines()
                            .any(|line| line == format!(r#"del "C:\Out\{n}\{marker}" 2>nul"#)),
                        "{file}: an old {marker} is removed first"
                    );
                }
                // The provider keys are read again after the lock, with the marker that it looked.
                assert!(early_line(&text, &format!(r#">"C:\Out\{n}\provider-checked.txt" echo checked"#)) > lock);
                assert!(text.contains(&format!(r#"del "C:\Out\{n}\unlock-failed.txt" 2>nul"#)));
            } else {
                assert!(locks.is_empty(), "{file} does not lock");
            }
            // Only the three roots, the way the steps are written.
            for (at, _) in text.match_indices(r"C:\") {
                let rest = &text[at..];
                assert!(
                    [r"C:\Trial", r"C:\Out", r"C:\Program Files\Sucrose"]
                        .iter()
                        .any(|root| rest.starts_with(root)),
                    "{file} names a path outside the three roots: {}",
                    &rest[..rest.len().min(60)]
                );
            }
            // Every PowerShell line is one quoted command without a quote or a percent sign inside and balanced single quotes.
            for line in text.lines().filter(|line| line.contains(PS_HEAD)) {
                let code = line.split_once(&format!("{PS_HEAD} \"")).expect("the head").1;
                let code = code
                    .strip_suffix('"')
                    .unwrap_or_else(|| panic!("{file}: unquoted end: {line}"));
                assert!(!code.contains('"') && !code.contains('%'), "{file}: {line}");
                assert_eq!(code.matches('\'').count() % 2, 0, "{file}: unbalanced quotes in {line}");
            }
            // The exit codes that matter are compared as text, never with errorlevel.
            assert!(!text.contains("if errorlevel 1 goto"), "{file}");
        }
        // Step 1: hashes, then the password, then the copy of the library, the pins, the sampler and the silent install.
        let prep = early_text(&root, "1-prep.cmd");
        let order = [
            "Get-FileHash",
            "net user WDAGUtilityAccount Sucrose-F1!",
            r#"xcopy /e /i /y /q "C:\Trial\library" "%APPDATA%\Sucrose""#,
            "'General','ConsentAnswered',$true",
            "sampler.csv",
        ];
        let lines: Vec<usize> = order.iter().map(|needle| early_line(&prep, needle)).collect();
        assert!(lines.windows(2).all(|pair| pair[0] < pair[1]), "{lines:?}");
        let install = early_line(&prep, r#"start /wait "" "C:\Trial\rust\"#);
        assert!(lines[4] < install);
        assert_eq!(prep.lines().nth(install + 1), Some("set RC=%ERRORLEVEL%"));
        assert_eq!(
            prep.lines().nth(install + 3),
            Some(r#"if not "%RC%"=="0" goto :installfailed"#)
        );
        assert!(
            prep.lines()
                .nth(install)
                .is_some_and(|line| line.ends_with(r#".exe" /s"#))
        );
        for pinned in [
            "'General','TelemetryData',$false",
            "'General','ExceptionData',$false",
            "'Hook','DiscordConnect',$false",
            "'Update','Auto',$false",
            r"'Library','Location',(Join-Path $env:APPDATA 'Sucrose\Library')",
        ] {
            assert!(prep.contains(pinned), "{pinned}");
        }
        let failed = prep
            .lines()
            .position(|line| line == ":installfailed")
            .expect("the label");
        assert_eq!(prep.lines().nth(failed + 1), Some("set STATE=failed"));
        let copy_failed = prep.lines().position(|line| line == ":copyfailed").expect("the label");
        assert_eq!(prep.lines().nth(copy_failed + 1), Some("set STATE=failed"));
        // It sets the password for a plain double-click the way 05-114 does: once through the Sandbox's own prompt.
        assert!(prep.contains("-Verb RunAs -Wait -PassThru") && prep.contains(":needadmin"));
        // Step 7 runs the uninstaller of the Uninstall entry with its window and records what is left; step 8 records the whole run.
        let uninstall = early_text(&root, "7-uninstall.cmd");
        assert!(uninstall.contains("UninstallString") && !uninstall.contains("QuietUninstallString"));
        for needle in [
            r#"reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Sucrose""#,
            r#"dir /s /b "C:\Program Files\Sucrose""#,
            r"uninstall-exitcode.txt",
        ] {
            assert!(uninstall.contains(needle), "step 7 holds {needle}");
        }
        let record = early_text(&root, "8-record.cmd");
        for needle in [
            r"{EFE32BAF-E6CE-4E8E-82D9-33F5B6788FD8}",
            r"Credential Providers",
            r#"dir /s /b "C:\Program Files\Sucrose""#,
            "Get-WinEvent",
            "LogonUI|sucrose_lockscreen",
            r"Microsoft\Windows\WER",
            r#"copy /y "C:\Program Files\Sucrose\LockScreen\Logs\LockScreen.log""#,
            r#"copy /y "C:\Program Files\Sucrose\LockScreen\Status.json""#,
            r"Sucrose\LockScreen",
            r"Cache\LockScreen\Picture.png",
        ] {
            assert!(record.contains(needle), "step 8 holds {needle}");
        }
    }

    #[test]
    fn the_round_f_still_step_writes_the_not_found_status_only_after_a_prompt() {
        let scratch = TargetScratch::new("final-still");
        let root = final_trial(&scratch);
        let still = early_text(&root, "6-still.cmd");
        // The status text exists once in the whole trial: inside the elevated call of this step.
        let mut holders = Vec::new();
        for file in FINAL_STEP_FILES {
            let text = early_text(&root, file);
            for (at, line) in text.lines().enumerate() {
                if line.contains("not_found") {
                    holders.push((file, at, line.to_owned()));
                }
            }
            if file != "6-still.cmd" {
                assert!(
                    !text.contains("Status.json\" >") && !text.contains("Set-Content 'C:\\Program Files"),
                    "{file} writes no status"
                );
            }
        }
        assert_eq!(holders.len(), 1, "{holders:?}");
        let (file, at, write) = &holders[0];
        assert_eq!(*file, "6-still.cmd");
        assert!(
            write.contains("-Verb RunAs") && write.contains("-Wait -PassThru") && write.ends_with("exit $p.ExitCode\""),
            "{write}"
        );
        assert!(
            write.contains(r"C:\Program Files\Sucrose\LockScreen\Status.json"),
            "{write}"
        );
        // The prompt is announced before it, the refused or failed prompt leaves the status alone and ends the step as failed.
        assert!(early_line(&still, "Windows asks for permission once: choose Yes.") < *at);
        assert_eq!(still.lines().nth(at + 1), Some("set RC=%ERRORLEVEL%"));
        assert_eq!(still.lines().nth(at + 3), Some(r#"if not "%RC%"=="0" goto :failed"#));
        let failed = still
            .lines()
            .position(|line| line == ":failed")
            .expect("the failed label");
        assert_eq!(still.lines().nth(failed + 1), Some("set STATE=failed"));
        assert_eq!(still.lines().nth(failed + 3), Some(":finish"));
        // Every other line that names Status.json only reads it (a copy out, an existence test).
        for line in still
            .lines()
            .filter(|line| line.contains("Status.json") && !line.contains("not_found") && !line.starts_with("echo "))
        {
            assert!(
                line.starts_with("if not exist ")
                    || line.starts_with(r#"copy /y "C:\Program Files\Sucrose\LockScreen\Status.json" "C:\Out\6\"#),
                "{line}"
            );
        }
        // The elevated code writes what the DLL's status file reads: the same keys, in the same order, as the serde form of 05-109.
        let status = sucrose_core::lock_screen::LockStatus {
            build: 1,
            ubr: 2,
            elements: Some(sucrose_core::lock_screen::Elements::NotFound),
            decoder: None,
            end: None,
        };
        let json = serde_json::to_string(&status).expect("json");
        assert!(json.contains(r#""elements":"not_found""#), "{json}");
        let keys: Vec<String> = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&json)
            .expect("an object")
            .keys()
            .cloned()
            .collect();
        assert_eq!(keys, ["build", "ubr", "elements", "decoder", "end"]);
        let object = write
            .split_once("@{")
            .expect("the object")
            .1
            .split_once('}')
            .expect("its end")
            .0;
        let names: Vec<&str> = object
            .split(';')
            .map(|pair| pair.split('=').next().expect("a name"))
            .collect();
        assert_eq!(names, keys, "{object}");
        assert!(
            object.contains("elements=''not_found''")
                && object.contains("decoder=$null")
                && object.contains("end=$null"),
            "{object}"
        );
        // Only step 1 (the password) and this step raise a prompt.
        for file in FINAL_STEP_FILES {
            let prompts = early_text(&root, file).contains("-Verb RunAs");
            assert_eq!(prompts, file == "1-prep.cmd" || file == "6-still.cmd", "{file}");
        }
        // It needs a Status.json (the Apply before it made one) and step 1.
        assert!(still.contains(r#"if not exist "C:\Program Files\Sucrose\LockScreen\Status.json" goto :nostatus"#));
        assert!(still.contains(r#"findstr /x /c:"done" "C:\Out\1\done.txt""#));
    }

    #[test]
    fn the_round_f_trial_needs_the_three_themes_and_the_installer() {
        // Every missing piece is named, and nothing is written before all of them are there.
        /// A way to break one input (packages, library, client), and the words the error has to hold.
        type Case = (&'static str, fn(&Path, &Path, &Path), &'static [&'static str]);
        let cases: [Case; 6] = [
            (
                "installer",
                |packages, _, _| {
                    for entry in fs::read_dir(packages).expect("packages").flatten() {
                        fs::remove_file(entry.path()).expect("remove");
                    }
                },
                &["x64 installer"],
            ),
            (
                "settings",
                |_, library, _| fs::remove_file(library.join("Setting").join("Sucrose.json")).expect("remove"),
                &["Sucrose.json", "--library"],
            ),
            (
                "video-file",
                |_, library, _| fs::remove_dir_all(library.join("Library").join("video-file")).expect("remove"),
                &["video-file", "--library"],
            ),
            (
                "tone-video",
                |_, library, _| fs::remove_dir_all(library.join("Library").join("tone-video")).expect("remove"),
                &["tone-video", "--library"],
            ),
            (
                "gif-anim",
                |_, library, _| fs::remove_dir_all(library.join("Library").join("gif-anim")).expect("remove"),
                &["gif-anim", "--library"],
            ),
            (
                "xtask",
                |_, _, xtask| fs::remove_file(xtask).expect("remove"),
                &["development client"],
            ),
        ];
        for (name, break_it, words) in cases {
            let scratch = TargetScratch::new(&format!("final-missing-{name}"));
            let (packages, library, xtask) = final_inputs(&scratch);
            break_it(&packages, &library, &xtask);
            let root = scratch.0.join("trial");
            let error = generate_final(&packages, &library, &xtask, &root).expect_err("a piece is missing");
            for word in words {
                assert!(error.contains(word), "{name}: {error}");
            }
            assert!(!root.exists(), "{name}: nothing is written: {error}");
        }
        // A program that imports the Visual C++ runtime is refused by name: the Sandbox has none until the setup installs it.
        for (which, relative) in [("installer", "rust"), ("xtask", "tools")] {
            for runtime in ["VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "MSVCP140.dll"] {
                let scratch = TargetScratch::new(&format!("final-vc-{which}"));
                let (packages, library, xtask) = final_inputs(&scratch);
                let bad = pe_imports::tests::image(true, &["kernel32.dll", runtime]);
                if which == "xtask" {
                    fs::write(&xtask, bad).expect("xtask");
                } else {
                    let exe = installer_name(ArchToken::X64, "26.12.17.0", Extension::Executable);
                    fs::write(packages.join(exe), bad).expect("installer");
                }
                let root = scratch.0.join("trial");
                let error =
                    generate_final(&packages, &library, &xtask, &root).expect_err("the runtime import is refused");
                assert!(
                    error.contains(relative) && error.contains(runtime) && error.contains("static runtime"),
                    "{which}: {error}"
                );
                assert!(!root.exists(), "{which}: nothing is written: {error}");
            }
        }
    }

    #[test]
    fn the_round_f_wsb_has_networking_on_and_a_read_only_payload() {
        // The setup downloads the Visual C++ runtime, which the Sandbox lacks, so the final trial needs the network (05-114: no
        // runtime in the Sandbox). The early trial's .wsb stays off.
        let text = trial_wsb(true, r"H:\x\payload", r"H:\x\out");
        assert!(text.contains("<Networking>Enable</Networking>"), "{text}");
        assert!(!text.contains("Disable"), "{text}");
        assert!(
            text.contains("<HostFolder>H:\\x\\payload</HostFolder>\n      <SandboxFolder>C:\\Trial</SandboxFolder>\n      <ReadOnly>true</ReadOnly>"),
            "{text}"
        );
        assert!(
            text.contains("<HostFolder>H:\\x\\out</HostFolder>\n      <SandboxFolder>C:\\Out</SandboxFolder>\n      <ReadOnly>false</ReadOnly>"),
            "{text}"
        );
        assert!(!text.contains("LogonCommand"), "nothing runs by itself in the Sandbox");
        assert!(early_wsb(r"H:\x\payload", r"H:\x\out").contains("<Networking>Disable</Networking>"));
        let scratch = TargetScratch::new("final-wsb");
        let root = final_trial(&scratch);
        let written = fs::read_to_string(root.join("round-f.wsb")).expect("the .wsb");
        assert!(written.contains("<Networking>Enable</Networking>"), "{written}");
        let payload = std::path::absolute(root.join("payload")).expect("absolute");
        assert!(
            written.contains(&format!(
                "<HostFolder>{}</HostFolder>",
                payload.display().to_string().trim_start_matches(r"\\?\")
            )),
            "{written}"
        );
    }

    #[test]
    fn the_round_f_arguments_name_the_packages_and_the_library() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let parsed = parse_args(&args(&["--trial", "round-f", "--packages", "p", "--library", "l"])).expect("parses");
        assert_eq!(
            (parsed.trial, parsed.packages, parsed.library),
            (Trial::RoundF, PathBuf::from("p"), PathBuf::from("l"))
        );
        assert!(
            parse_args(&args(&["--trial", "round-f", "--packages", "p"])).is_err(),
            "--library is required"
        );
        assert!(
            parse_args(&args(&["--trial", "round-f", "--library", "l"])).is_err(),
            "--packages is required"
        );
        for extra in [["--app", "a"], ["--media", "m"]] {
            assert!(
                parse_args(&args(&[
                    "--trial",
                    "round-f",
                    "--packages",
                    "p",
                    "--library",
                    "l",
                    extra[0],
                    extra[1]
                ]))
                .is_err(),
                "{extra:?}"
            );
        }
        assert!(
            parse_args(&args(&[
                "--trial",
                "round-f",
                "--packages",
                "p",
                "--library",
                "l",
                "--rebuild"
            ]))
            .is_err()
        );
        assert!(parse_args(&args(&["--trial", "round-e", "--packages", "p", "--library", "l"])).is_err());
        assert!(
            parse_args(&args(&[
                "--trial",
                "round-f-early",
                "--app",
                "a",
                "--media",
                "m",
                "--library",
                "l"
            ]))
            .is_err()
        );
    }

    #[test]
    fn the_trial_sampler_writes_the_cpu_time_with_the_invariant_culture() {
        // The Sandbox is Turkish: a decimal comma would split a row of the CSV into seven fields (05-114).
        let mut start = Script::default();
        trial_sampler_start(&mut start);
        let text = start.text();
        assert!(text.contains("InvariantCulture"), "{text}");
        assert!(
            text.contains("TotalProcessorTime.TotalSeconds,3).ToString([Globalization.CultureInfo]::InvariantCulture)")
        );
    }
}
