//! `cargo xtask audio-probe`: read the audio sessions of the Sucrose process tree (service, renderers, the web engine
//! processes and whatever a renderer started) on the default render device and report, per process, the session level, the
//! peak of its stream and what is audible (level x peak). Sound is checked by number, never by ear.
//!
//! The probe only reads. It never sets a level or a mute, and it names no process outside the Sucrose tree: a session is
//! kept or skipped by its process id before anything else about it is looked at, and only roles are printed, never names.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use sucrose_platform::audio::{SessionLevel, descendants};
use sucrose_platform::audio_session_levels;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::measure::{Side, application_pids, classify};

const USAGE: &str = "usage:
  cargo xtask audio-probe [--label <text>] [--duration-ms <n>] [--interval-ms <n>] [--out <json>]

  --label        name printed on every line (default audio)
  --duration-ms  how long to sample (default 3000)
  --interval-ms  spacing of the samples (default 200)
  --out          also write the readings and the summary as JSON

Reads, without changing anything, the audio sessions of every sucrose.exe process and the processes they started on the
default render device. Per sample and session: 'audio session label=.. pid=.. role=.. level=.. peak=.. audible=..'; at the
end one 'audio summary' line. Exit 1 when no Sucrose process runs or the sessions cannot be read.
";
const DEFAULT_DURATION_MS: u64 = 3_000;
const DEFAULT_INTERVAL_MS: u64 = 200;
/// The role of a process of the Sucrose tree that is none of the measured roles.
const CHILD_ROLE: &str = "child";

#[derive(Debug, PartialEq, Eq)]
struct Args {
    label: String,
    duration_ms: u64,
    interval_ms: u64,
    out: Option<String>,
}

fn number(text: &str, flag: &str) -> Result<u64, String> {
    text.parse::<u64>()
        .map_err(|_| format!("{flag} must be a whole number of milliseconds, not '{text}'"))
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut parsed = Args {
        label: "audio".to_owned(),
        duration_ms: DEFAULT_DURATION_MS,
        interval_ms: DEFAULT_INTERVAL_MS,
        out: None,
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |flag: &str| {
            it.next()
                .map(String::as_str)
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match arg.as_str() {
            "--label" => value("--label")?.clone_into(&mut parsed.label),
            "--duration-ms" => parsed.duration_ms = number(value("--duration-ms")?, "--duration-ms")?,
            "--interval-ms" => parsed.interval_ms = number(value("--interval-ms")?, "--interval-ms")?,
            "--out" => parsed.out = Some(value("--out")?.to_owned()),
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    if parsed.interval_ms == 0 {
        return Err("--interval-ms must be at least 1".to_owned());
    }
    Ok(parsed)
}

/// One running process, as much as the probe needs.
#[derive(Debug, Clone)]
struct Proc {
    pid: u32,
    parent: u32,
    name: String,
    cmd: Vec<String>,
}

fn list_processes(system: &mut System) -> Vec<Proc> {
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet),
    );
    system
        .processes()
        .values()
        .map(|process| Proc {
            pid: process.pid().as_u32(),
            parent: process.parent().map_or(0, Pid::as_u32),
            name: process.name().to_string_lossy().into_owned(),
            cmd: process.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect(),
        })
        .collect()
}

/// Every process of the Sucrose tree with its role: each `sucrose.exe` and everything below it. A process the measurement
/// knows (service, renderer, cef, webview2) gets that role, an app a renderer started is an `application`, any other member
/// of the tree is a `child`.
fn sucrose_tree(processes: &[Proc]) -> BTreeMap<u32, String> {
    let pairs: Vec<(u32, u32)> = processes.iter().map(|p| (p.pid, p.parent)).collect();
    let is_sucrose = |name: &str| {
        let lower = name.to_ascii_lowercase();
        lower.strip_suffix(".exe").unwrap_or(&lower) == "sucrose"
    };
    let mut tree = BTreeMap::new();
    for root in processes.iter().filter(|p| is_sucrose(&p.name)) {
        for pid in descendants(root.pid, &pairs) {
            tree.entry(pid).or_insert_with(String::new);
        }
    }
    for process in processes {
        if let Some(role) = tree.get_mut(&process.pid) {
            CHILD_ROLE.clone_into(role);
            if let Some(known) = classify(Side::Rust, &process.name, &process.cmd) {
                known.clone_into(role);
            }
        }
    }
    // An app a renderer started (an Application wallpaper) is labelled the way `cargo xtask measure` labels it.
    let named: Vec<(u32, u32, &str)> = processes.iter().map(|p| (p.pid, p.parent, p.name.as_str())).collect();
    let renderers: Vec<u32> = tree
        .iter()
        .filter(|(_, role)| *role == "renderer")
        .map(|(pid, _)| *pid)
        .collect();
    for pid in application_pids(&named, &renderers) {
        tree.insert(pid, "application".to_owned());
    }
    tree
}

/// One reading of one session at one sample.
#[derive(Debug, Clone, Serialize)]
struct Reading {
    t_ms: u64,
    pid: u32,
    role: String,
    active: bool,
    muted: bool,
    level: f32,
    peak: f32,
    audible: f32,
}

impl Reading {
    fn new(t_ms: u64, role: &str, session: &SessionLevel) -> Self {
        Self {
            t_ms,
            pid: session.process,
            role: role.to_owned(),
            active: session.active,
            muted: session.muted,
            level: session.level,
            peak: session.peak,
            audible: session.audible(),
        }
    }

    fn line(&self, label: &str) -> String {
        format!(
            "audio session label={label} pid={} role={} level={:.3} peak={:.6} audible={:.6}",
            self.pid, self.role, self.level, self.peak, self.audible
        )
    }
}

#[derive(Debug, Serialize)]
struct Summary {
    label: String,
    /// Sessions seen (one per process, however many samples).
    sessions: usize,
    /// Sessions that were audible in at least one sample.
    audible_sessions: usize,
    max_audible: f32,
    /// The largest audible value of each process.
    per_pid: BTreeMap<u32, f32>,
}

impl Summary {
    fn new(label: &str, readings: &[Reading]) -> Self {
        let mut per_pid: BTreeMap<u32, f32> = BTreeMap::new();
        for reading in readings {
            let top = per_pid.entry(reading.pid).or_insert(0.0);
            *top = top.max(reading.audible);
        }
        Self {
            label: label.to_owned(),
            sessions: per_pid.len(),
            audible_sessions: per_pid.values().filter(|top| **top > 0.0).count(),
            max_audible: per_pid.values().copied().fold(0.0, f32::max),
            per_pid,
        }
    }

    fn line(&self) -> String {
        let mut per_pid = String::new();
        for (pid, top) in &self.per_pid {
            if !per_pid.is_empty() {
                per_pid.push(',');
            }
            let _ = write!(per_pid, "{pid}:{top:.6}");
        }
        if per_pid.is_empty() {
            per_pid.push('-');
        }
        format!(
            "audio summary label={} sessions={} audible_sessions={} max_audible={:.6} per_pid={per_pid}",
            self.label, self.sessions, self.audible_sessions, self.max_audible
        )
    }
}

#[derive(Debug, Serialize)]
struct Report {
    label: String,
    duration_ms: u64,
    interval_ms: u64,
    readings: Vec<Reading>,
    summary: Summary,
}

/// Runs `cargo xtask audio-probe`.
pub fn run(args: &[String]) -> ExitCode {
    let args = match parse_args(args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("failed: {message}");
            eprint!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match probe(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("failed: {message}");
            ExitCode::FAILURE
        }
    }
}

fn probe(args: &Args) -> Result<(), String> {
    let mut system = System::new().map_err(|error| format!("cannot read system information: {error}"))?;
    let started = Instant::now();
    let mut readings = Vec::new();
    loop {
        let tree = sucrose_tree(&list_processes(&mut system));
        if tree.is_empty() {
            // A probe that found nothing to read must not look like silence.
            return Err("no sucrose.exe process runs: nothing to read".to_owned());
        }
        let pids: Vec<u32> = tree.keys().copied().collect();
        let t_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let sessions =
            audio_session_levels(&pids).map_err(|error| format!("the audio sessions could not be read: {error}"))?;
        for session in &sessions {
            let role = tree.get(&session.process).map_or(CHILD_ROLE, String::as_str);
            let reading = Reading::new(t_ms, role, session);
            println!("{}", reading.line(&args.label));
            readings.push(reading);
        }
        if started.elapsed() >= Duration::from_millis(args.duration_ms) {
            break;
        }
        thread::sleep(Duration::from_millis(args.interval_ms));
    }
    let summary = Summary::new(&args.label, &readings);
    println!("{}", summary.line());
    if let Some(out) = &args.out {
        let report = Report {
            label: args.label.clone(),
            duration_ms: args.duration_ms,
            interval_ms: args.interval_ms,
            readings,
            summary,
        };
        let json = serde_json::to_string_pretty(&report).map_err(|error| format!("writing the result: {error}"))?;
        if let Some(parent) = Path::new(out).parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|error| format!("creating {}: {error}", parent.display()))?;
        }
        fs::write(out, json).map_err(|error| format!("writing {out}: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn proc(pid: u32, parent: u32, name: &str, cmd: &[&str]) -> Proc {
        Proc {
            pid,
            parent,
            name: name.to_owned(),
            cmd: strings(cmd),
        }
    }

    fn session(process: u32, level: f32, peak: f32, muted: bool) -> SessionLevel {
        SessionLevel {
            process,
            active: true,
            muted,
            level,
            peak,
        }
    }

    #[test]
    fn the_arguments_have_defaults_and_refuse_a_bad_value() {
        let defaults = parse_args(&[]).expect("defaults");
        assert_eq!(defaults.label, "audio");
        assert_eq!(defaults.duration_ms, 3_000);
        assert_eq!(defaults.interval_ms, 200);
        let given = parse_args(&strings(&[
            "--label",
            "mpv-100",
            "--duration-ms",
            "500",
            "--interval-ms",
            "50",
            "--out",
            "x.json",
        ]))
        .expect("given");
        assert_eq!(given.label, "mpv-100");
        assert_eq!(given.out.as_deref(), Some("x.json"));
        assert!(parse_args(&strings(&["--interval-ms", "0"])).is_err());
        assert!(parse_args(&strings(&["--duration-ms", "soon"])).is_err());
        assert!(parse_args(&strings(&["--label"])).is_err());
        assert!(parse_args(&strings(&["--volume", "1"])).is_err());
    }

    #[test]
    fn the_tree_holds_sucrose_processes_and_what_they_started_with_their_roles_and_nothing_else() {
        let processes = [
            proc(1, 0, "explorer.exe", &[]),
            proc(10, 1, "sucrose.exe", &["sucrose.exe"]),
            proc(11, 10, "sucrose.exe", &["sucrose.exe", "--render", "0"]),
            proc(12, 11, "sucrose.exe", &["sucrose.exe", "--type=gpu-process"]),
            proc(13, 11, "helper.exe", &[]),
            proc(14, 13, "helper-child.exe", &[]),
            proc(20, 1, "spotify.exe", &[]),
            proc(21, 20, "spotify.exe", &[]),
        ];

        let tree = sucrose_tree(&processes);

        assert_eq!(tree.get(&10).map(String::as_str), Some("service"));
        assert_eq!(tree.get(&11).map(String::as_str), Some("renderer"));
        assert_eq!(tree.get(&12).map(String::as_str), Some("cef"));
        assert_eq!(tree.get(&13).map(String::as_str), Some("application"));
        assert_eq!(tree.get(&14).map(String::as_str), Some("application"));
        for other in [1, 20, 21] {
            assert!(!tree.contains_key(&other), "{other} is outside the Sucrose tree");
        }
    }

    #[test]
    fn without_a_sucrose_process_the_tree_is_empty() {
        assert!(sucrose_tree(&[proc(1, 0, "explorer.exe", &[])]).is_empty());
    }

    #[test]
    fn both_sides_of_the_silence_boundary_come_from_the_same_numbers() {
        let readings = [
            Reading::new(0, "renderer", &session(11, 1.0, 0.04, false)),
            Reading::new(0, "service", &session(10, 0.0, 0.9, false)),
            Reading::new(0, "cef", &session(12, 1.0, 0.0, false)),
            Reading::new(0, "child", &session(13, 1.0, 1.0, true)),
        ];

        assert!(readings[0].audible > 0.0, "level 1.0 with a peak above 0 is audible");
        assert_eq!(readings[1].audible, 0.0, "level 0 is silent");
        assert_eq!(readings[2].audible, 0.0, "peak 0 is silent");
        assert_eq!(readings[3].audible, 0.0, "a muted session is silent");
        assert!(readings[0].line("t").contains("role=renderer"));
        assert!(
            readings[0]
                .line("t")
                .contains("level=1.000 peak=0.040000 audible=0.040000")
        );
    }

    #[test]
    fn the_summary_counts_sessions_once_and_keeps_the_largest_audible_value_per_process() {
        let readings = [
            Reading::new(0, "renderer", &session(11, 1.0, 0.1, false)),
            Reading::new(200, "renderer", &session(11, 1.0, 0.3, false)),
            Reading::new(0, "service", &session(10, 1.0, 0.0, false)),
        ];

        let summary = Summary::new("mpv-100", &readings);

        assert_eq!(summary.sessions, 2);
        assert_eq!(summary.audible_sessions, 1);
        assert!((summary.max_audible - 0.3).abs() < 1e-6);
        assert_eq!(
            summary.line(),
            "audio summary label=mpv-100 sessions=2 audible_sessions=1 max_audible=0.300000 per_pid=10:0.000000,11:0.300000"
        );
    }

    #[test]
    fn a_tree_without_sessions_summarizes_to_zero_sessions() {
        let summary = Summary::new("quiet", &[]);

        assert_eq!(summary.sessions, 0);
        assert_eq!(
            summary.line(),
            "audio summary label=quiet sessions=0 audible_sessions=0 max_audible=0.000000 per_pid=-"
        );
    }
}
