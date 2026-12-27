//! What `pmset -g assertions` lists: who keeps a Mac awake, and for whom. `macos_audio.rs` includes this file; as a test
//! program of its own it checks the reader on every OS.

/// One power assertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assertion {
    /// The process that holds it, and its name.
    pub holder: u32,
    pub program: String,
    /// Its type, such as `PreventUserIdleSystemSleep`.
    pub kind: String,
    /// The process it was taken for, when the holder says so: `coreaudiod` holds one for each program whose device runs.
    pub made_for: Option<u32>,
}

/// The assertions of the part "Listed by owning process".
pub fn assertions(text: &str) -> Vec<Assertion> {
    let mut found: Vec<Assertion> = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(owner) = line.strip_prefix("Created for PID:") {
            let digits: String = owner.trim().chars().take_while(char::is_ascii_digit).collect();
            if let Some(last) = found.last_mut() {
                last.made_for = digits.parse().ok();
            }
        } else if let Some(assertion) = assertion(line) {
            found.push(assertion);
        }
    }
    found
}

/// `pid 524(coreaudiod): [0x0000a1b200058ab1] 00:00:03 PreventUserIdleSystemSleep named: "..."`
fn assertion(line: &str) -> Option<Assertion> {
    let (holder, rest) = line.strip_prefix("pid ")?.split_once('(')?;
    let (program, rest) = rest.split_once("):")?;
    // The number of the assertion and how long it has been held stand before the type.
    let kind = rest
        .split_whitespace()
        .find(|word| word.starts_with(|first: char| first.is_ascii_alphabetic()))?;
    Some(Assertion {
        holder: holder.trim().parse().ok()?,
        program: program.to_owned(),
        kind: kind.to_owned(),
        made_for: None,
    })
}

#[test]
fn the_assertions_are_read_with_the_process_they_were_made_for() {
    let text = "\
2026-12-27 01:02:03 +0000
Assertion status system-wide:
   BackgroundTask                 0
   PreventUserIdleDisplaySleep    1
   PreventUserIdleSystemSleep     1
Listed by owning process:
   pid 524(coreaudiod): [0x0000a1b200058ab1] 00:00:03 PreventUserIdleSystemSleep named: \"com.apple.audio.dev.sucrose.Sucrose.tap.X.context.preventuseridlesleep\"
\tCreated for PID: 83064.
\tResources: audio-in dev.sucrose.Sucrose.tap.X
   pid 46901(sucrose): [0x0000075f0005828e] 00:00:00 PreventUserIdleDisplaySleep named: \"Sucrose: a wallpaper is playing\"
   pid 88(a (strange) name): [0x0000075f0005828f] 01:42:10 UserIsActive named: \"x\"
\tTimeout will fire in 598 secs Action=TimeoutActionRelease
No kernel assertions.
Idle sleep preventers: IODisplayWrangler
";
    let entry = |holder, program: &str, kind: &str, made_for| Assertion {
        holder,
        program: program.to_owned(),
        kind: kind.to_owned(),
        made_for,
    };
    assert_eq!(
        assertions(text),
        [
            entry(524, "coreaudiod", "PreventUserIdleSystemSleep", Some(83064)),
            entry(46901, "sucrose", "PreventUserIdleDisplaySleep", None),
            entry(88, "a (strange) name", "UserIsActive", None),
        ]
    );
    assert!(assertions("Listed by owning process:\n").is_empty());
}
