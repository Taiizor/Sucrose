//! The policy tests of the shared client (SEC-01, D-40): nothing else in the workspace talks HTTP on its own, nothing
//! switches certificate validation off, the lock file holds no second TLS stack, and the test seam never reaches a product
//! build. The rules are pure functions over text (tested on strings below) and are then run on the tree this crate ships in.
//!
//! `exp/` and `src/` are not workspace members and are not scanned. This file names the tokens it hunts for, so it is excluded from
//! every source scan (compared by canonical path).

use std::{
    fs,
    path::{Path, PathBuf},
};

/// The token that names the HTTP library; only `crates/sucrose-http/src/` may use it.
const UREQ_PATH: &str = concat!("ureq", "::");
const UREQ_USE: &str = concat!("use ", "ureq");
/// The call that switches certificate validation off; nothing may use it.
const DISABLE: &str = concat!("disable_", "verification");

/// What a source file does wrong, one line per finding.
fn source_findings(text: &str, in_sucrose_http_src: bool) -> Vec<String> {
    let mut findings = Vec::new();
    if text.contains(DISABLE) {
        findings.push(format!("names {DISABLE}"));
    }
    if !in_sucrose_http_src && (text.contains(UREQ_PATH) || text.contains(UREQ_USE)) {
        findings.push("uses ureq outside crates/sucrose-http/src".to_owned());
    }
    findings
}

/// Whether a member manifest lists `ureq` as a dependency of any table.
fn manifest_lists_ureq(text: &str) -> bool {
    text.lines().map(str::trim).any(|line| {
        let key = line.split(['=', '.', ' ']).next().unwrap_or_default();
        key == "ureq" || line.starts_with("[dependencies.ureq]") || line.starts_with("[build-dependencies.ureq]")
    })
}

/// Whether a `[dependencies]`-like table (not `[dev-dependencies]`) of a manifest turns on `test-support`.
fn manifest_enables_test_support(text: &str) -> bool {
    let mut table = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            table = header.trim_end_matches(']').to_owned();
            continue;
        }
        let normal = table == "dependencies"
            || table == "build-dependencies"
            || table == "workspace.dependencies"
            || (table.starts_with("target.") && table.ends_with("dependencies"))
            || table.starts_with("dependencies.")
            || table.starts_with("build-dependencies.")
            || table.starts_with("workspace.dependencies.");
        // Other crates have their own `test-support` feature (the GPUI one is on in the root manifest); only this crate's counts.
        let about_client = table.ends_with(".sucrose-http") || line.starts_with("sucrose-http");
        if normal && about_client && line.contains("test-support") {
            return true;
        }
    }
    false
}

/// The names of the packages in a `Cargo.lock` that are a second TLS stack.
fn forbidden_lock_packages(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("name = \""))
        .filter_map(|rest| rest.strip_suffix('"'))
        .filter(|name| matches!(*name, "native-tls" | "openssl" | "openssl-sys"))
        .map(str::to_owned)
        .collect()
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root exists")
}

/// Every `.rs` file under `crates/`, `apps/` and `xtask/`, without build output.
fn rust_files(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() {
                if name != "target" && name != ".git" && name != "node_modules" {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    for top in ["crates", "apps", "xtask"] {
        walk(&root.join(top), &mut files);
    }
    files
}

/// The manifests of the workspace members (the root one is not a member's).
fn member_manifests(root: &Path) -> Vec<PathBuf> {
    let mut manifests = vec![root.join("xtask/Cargo.toml")];
    for top in ["crates", "apps"] {
        if let Ok(entries) = fs::read_dir(root.join(top)) {
            manifests.extend(
                entries
                    .flatten()
                    .map(|entry| entry.path().join("Cargo.toml"))
                    .filter(|path| path.is_file()),
            );
        }
    }
    manifests
}

#[test]
fn source_rules_on_strings() {
    let call = format!("let agent = {UREQ_PATH}Agent::new();");
    assert_eq!(
        source_findings(&call, false).len(),
        1,
        "ureq outside the client crate is a finding"
    );
    assert!(
        source_findings(&call, true).is_empty(),
        "inside crates/sucrose-http/src it is the point"
    );
    assert_eq!(source_findings(&format!("{UREQ_USE};"), false).len(), 1);
    let off = format!(".{DISABLE}()");
    assert_eq!(
        source_findings(&off, true).len(),
        1,
        "switching validation off is never allowed, also in the client crate"
    );
    assert_eq!(source_findings(&off, false).len(), 1);
    assert!(source_findings("let client = sucrose_http::Client::new(None);", false).is_empty());
}

#[test]
fn manifest_rules_on_strings() {
    assert!(manifest_lists_ureq("[dependencies]\nureq = { workspace = true }\n"));
    assert!(manifest_lists_ureq("[dependencies]\nureq = \"3\"\n"));
    assert!(manifest_lists_ureq("[dependencies.ureq]\nversion = \"3\"\n"));
    assert!(manifest_lists_ureq("[dev-dependencies]\nureq.workspace = true\n"));
    assert!(!manifest_lists_ureq(
        "[dependencies]\nureq-proto = \"0.7\"\nsucrose-http = { workspace = true }\n"
    ));

    assert!(manifest_enables_test_support(
        "[dependencies]\nsucrose-http = { workspace = true, features = [\"test-support\"] }\n"
    ));
    assert!(manifest_enables_test_support(
        "[workspace.dependencies]\nsucrose-http = { path = \"x\", features = [\"test-support\"] }\n"
    ));
    assert!(manifest_enables_test_support(
        "[dependencies.sucrose-http]\nworkspace = true\nfeatures = [\"test-support\"]\n"
    ));
    assert!(manifest_enables_test_support(
        "[target.'cfg(windows)'.dependencies]\nsucrose-http = { workspace = true, features = [\"test-support\"] }\n"
    ));
    assert!(!manifest_enables_test_support(
        "[dev-dependencies]\nsucrose-http = { path = \".\", features = [\"test-support\"] }\n"
    ));
    assert!(!manifest_enables_test_support(
        "[features]\ntest-support = []\n[dependencies]\nsucrose-http = { workspace = true }\n"
    ));

    assert!(!manifest_enables_test_support(
        "[dependencies]\ngpui = { package = \"gpui-pre\", features = [\"test-support\"] }\n"
    ));

    let lock =
        "[[package]]\nname = \"ureq\"\n\n[[package]]\nname = \"native-tls\"\n\n[[package]]\nname = \"openssl-probe\"\n";
    assert_eq!(
        forbidden_lock_packages(lock),
        ["native-tls"],
        "openssl-probe is not openssl"
    );
    assert!(forbidden_lock_packages("[[package]]\nname = \"rustls\"\n").is_empty());
}

#[test]
fn only_sucrose_http_calls_ureq_and_nothing_disables_verification() {
    let root = workspace_root();
    let own = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/policy.rs")
        .canonicalize()
        .expect("this file exists");
    let client_src = root
        .join("crates/sucrose-http/src")
        .canonicalize()
        .expect("the client crate exists");
    let mut problems = Vec::new();
    let files = rust_files(&root);
    assert!(
        files.len() > 50,
        "the walk found only {} files, so it is looking in the wrong place",
        files.len()
    );
    for path in files {
        let canonical = path.canonicalize().expect("a listed file exists");
        if canonical == own {
            continue;
        }
        let text = fs::read_to_string(&path).expect("a source file is UTF-8");
        for finding in source_findings(&text, canonical.starts_with(&client_src)) {
            problems.push(format!(
                "{}: {finding}",
                path.strip_prefix(&root).unwrap_or(&path).display()
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn no_other_member_depends_on_ureq_and_the_test_seam_stays_in_dev_dependencies() {
    let root = workspace_root();
    let client = root
        .join("crates/sucrose-http/Cargo.toml")
        .canonicalize()
        .expect("the client manifest exists");
    let mut problems = Vec::new();
    let manifests = member_manifests(&root);
    assert!(
        manifests.len() > 10,
        "the walk found only {} manifests",
        manifests.len()
    );
    for path in manifests {
        let text = fs::read_to_string(&path).expect("a manifest is UTF-8");
        let shown = path.strip_prefix(&root).unwrap_or(&path).display().to_string();
        if path.canonicalize().expect("a listed manifest exists") != client && manifest_lists_ureq(&text) {
            problems.push(format!("{shown}: lists ureq; depend on sucrose-http instead"));
        }
        if manifest_enables_test_support(&text) {
            problems.push(format!("{shown}: a [dependencies] entry turns on test-support"));
        }
    }
    let root_manifest = fs::read_to_string(root.join("Cargo.toml")).expect("the root manifest exists");
    if manifest_enables_test_support(&root_manifest) {
        problems.push("Cargo.toml: a dependency entry turns on test-support".to_owned());
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_lock_file_holds_no_second_tls_stack() {
    let lock = fs::read_to_string(workspace_root().join("Cargo.lock")).expect("the lock file exists");
    assert!(
        lock.contains("name = \"rustls\""),
        "the lock file is not the one of this workspace"
    );
    let found = forbidden_lock_packages(&lock);
    assert!(found.is_empty(), "Cargo.lock holds {found:?}");
}
