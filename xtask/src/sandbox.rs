//! The Windows Sandbox trials as generated files (SVC-03, SVC-04, TRAY-04, D-08): `cargo xtask sandbox --trial round-e --packages <dir>`.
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

use crate::{fetch_engines, package, serve_update, target_dir, update_keys};

const USAGE: &str = "usage: cargo xtask sandbox --trial round-e --packages <dir> [--arch x64] [--rebuild]";

/// The only trial there is.
const TRIAL_NAME: &str = "round-e";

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

#[derive(Debug)]
struct Options {
    packages: PathBuf,
    rebuild: bool,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut trial: Option<String> = None;
    let mut packages: Option<PathBuf> = None;
    let mut rebuild = false;
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let mut value = |name: &str| rest.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match flag.as_str() {
            "--trial" => trial = Some(value("--trial")?),
            "--packages" => packages = Some(PathBuf::from(value("--packages")?)),
            "--arch" => {
                if value("--arch")? != "x64" {
                    return Err("the trial runs on the x64 Sandbox: --arch x64 is the only value".to_owned());
                }
            }
            "--rebuild" => rebuild = true,
            other => return Err(format!("unknown argument '{other}'\n{USAGE}")),
        }
    }
    if trial.as_deref() != Some(TRIAL_NAME) {
        return Err(format!("--trial {TRIAL_NAME} is the only trial\n{USAGE}"));
    }
    let packages = packages.ok_or_else(|| format!("--packages <dir> is required\n{USAGE}"))?;
    Ok(Options { packages, rebuild })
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

/// `cargo xtask sandbox --trial round-e --packages <dir> [--arch x64] [--rebuild]`.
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
    match generate(&options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("failed: {message}");
            ExitCode::FAILURE
        }
    }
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
}
