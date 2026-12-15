//! The Userinit transforms (TRAY-04, D-36) on the values Windows and the C# app write. Every test here is read-only: none
//! writes HKLM, the Userinit value or the backup key, and none raises an elevation prompt. The only writer is the
//! elevated verb itself, which a person starts (05-18).

use sucrose_platform::userinit::{
    UserinitError, add_token, has_token, has_userinit, quote_if_needed, remove_tokens, same_path,
};

const DEFAULT: &str = r"C:\WINDOWS\system32\userinit.exe,";
const OURS: &str = r"C:\Users\someone\AppData\Local\Sucrose\sucrose.exe";

#[test]
fn the_default_value_gets_our_path_last_with_the_trailing_comma() {
    let added = add_token(DEFAULT, OURS).expect("the default value has userinit.exe");

    assert_eq!(added, format!("{DEFAULT}{OURS},"));
    assert_eq!(
        remove_tokens(&added, OURS),
        DEFAULT,
        "removal restores the default value"
    );
}

#[test]
fn a_value_without_userinit_exe_is_an_error_and_nothing_to_write() {
    for value in [
        "",
        ",",
        r"C:\tools\other.exe,",
        r"C:\x\notuserinit.exe,",
        r"C:\x\userinit.exe.bak,",
    ] {
        assert_eq!(add_token(value, OURS), Err(UserinitError::NoUserinit), "{value:?}");
        assert!(!has_userinit(value), "{value:?}");
    }
}

#[test]
fn a_value_without_the_trailing_comma_gets_one() {
    let added = add_token(r"C:\WINDOWS\system32\userinit.exe", OURS).expect("userinit.exe is there");

    assert_eq!(added, format!("{DEFAULT}{OURS},"));
}

#[test]
fn programs_before_and_after_userinit_keep_their_order() {
    let value = r"C:\a\first.exe,C:\WINDOWS\system32\userinit.exe,C:\b\last.exe,";

    let added = add_token(value, OURS).expect("userinit.exe is there");

    assert_eq!(
        added,
        format!(r"C:\a\first.exe,C:\WINDOWS\system32\userinit.exe,C:\b\last.exe,{OURS},")
    );
    assert_eq!(remove_tokens(&added, OURS), value);
}

#[test]
fn our_path_in_another_case_quoted_or_not_is_ours() {
    for present in [
        format!("{DEFAULT}{},", OURS.to_ascii_uppercase()),
        format!("{DEFAULT}\"{OURS}\","),
        format!("{DEFAULT} {OURS} ,"),
    ] {
        assert!(has_token(&present, OURS), "{present:?}");
        assert_eq!(
            add_token(&present, OURS).as_deref(),
            Ok(present.as_str()),
            "adding again changes nothing"
        );
        assert_eq!(remove_tokens(&present, OURS), DEFAULT, "{present:?}");
    }
}

#[test]
fn the_legacy_launcher_token_is_not_ours_and_stays() {
    let legacy = r"C:\Users\someone\AppData\Local\Sucrose\Sucrose.Launcher.exe";
    let value = format!("{DEFAULT}{legacy},");

    assert!(!has_token(&value, OURS));
    assert_eq!(
        remove_tokens(&value, OURS),
        value,
        "nothing of ours: the value is returned as it is"
    );
    let added = add_token(&value, OURS).expect("userinit.exe is there");
    assert_eq!(added, format!("{value}{OURS},"), "the legacy token stays in place");
    assert_eq!(remove_tokens(&added, OURS), value);
}

#[test]
fn the_legacy_dll_spelling_of_our_own_path_is_removed() {
    // The legacy helper forced the extension to .exe when it wrote the token and used the path as given when it removed
    // it (the C# Launcher's path always ends in .exe, so that matched there). A .dll spelling of our own path is ours.
    let dll = r"C:\Users\someone\AppData\Local\Sucrose\sucrose.dll";
    let value = format!("{DEFAULT}{dll},");

    assert!(same_path(dll, OURS));
    assert_eq!(remove_tokens(&value, OURS), DEFAULT);
}

#[test]
fn adding_twice_and_removing_twice_change_nothing_more() {
    let once = add_token(DEFAULT, OURS).expect("first add");
    assert_eq!(add_token(&once, OURS).as_deref(), Ok(once.as_str()), "second add");

    let gone = remove_tokens(&once, OURS);
    assert_eq!(remove_tokens(&gone, OURS), gone, "second removal");
    assert_eq!(gone, DEFAULT);
}

#[test]
fn a_path_with_a_space_is_quoted() {
    let spaced = r"C:\Users\Some One\AppData\Local\Sucrose\sucrose.exe";

    let added = add_token(DEFAULT, spaced).expect("userinit.exe is there");

    assert_eq!(added, format!("{DEFAULT}\"{spaced}\","));
    assert_eq!(quote_if_needed(spaced), format!("\"{spaced}\""));
    assert_eq!(quote_if_needed(OURS), OURS);
    assert_eq!(
        quote_if_needed(&format!("\"{spaced}\"")),
        format!("\"{spaced}\""),
        "not quoted twice"
    );
    assert_eq!(remove_tokens(&added, spaced), DEFAULT);
}

#[test]
fn a_path_that_would_break_the_value_is_refused() {
    for bad in [
        "",
        "sucrose.exe",
        r"C:\a,b\sucrose.exe",
        "C:\\a\"b\\sucrose.exe",
        "C:\\a\nb\\sucrose.exe",
    ] {
        assert_eq!(add_token(DEFAULT, bad), Err(UserinitError::BadPath), "{bad:?}");
    }
}

#[test]
fn priority_startup_is_a_capability_only_where_the_os_has_a_userinit_value() {
    assert_eq!(
        sucrose_platform::current().capabilities().priority_startup,
        cfg!(windows)
    );
}

#[cfg(not(windows))]
#[test]
fn priority_startup_is_unsupported_where_there_is_no_userinit_value() {
    use sucrose_platform::ElevatedVerb;

    let platform = sucrose_platform::current();
    let exe = std::env::current_exe().expect("the test executable");

    // No elevated step exists here: asking for one is an error, never a prompt and never a pretended success.
    for verb in [
        ElevatedVerb::UserinitAdd,
        ElevatedVerb::UserinitRemove,
        ElevatedVerb::PowerOverrideAdd,
        ElevatedVerb::PowerOverrideRemove,
        ElevatedVerb::UserinitReplaceLegacy,
    ] {
        assert!(platform.run_elevated(verb).is_err(), "{verb:?}");
    }
    assert_eq!(
        platform.userinit_state(&exe),
        sucrose_platform::AutostartState::default()
    );
}

/// Where there is no Userinit value the token is known to be absent: an error would make a stored Priority count as
/// there (the service's rule for an entry it cannot read) and keep the user from leaving it.
#[cfg(not(windows))]
#[test]
fn an_os_without_a_userinit_value_has_no_token_and_no_read_error() {
    let exe = std::path::Path::new("/opt/sucrose/sucrose");

    assert_eq!(sucrose_platform::userinit_exists(exe), Ok(false));
    assert!(!sucrose_platform::userinit_state(exe).entry_present);
}

/// Reads the real Userinit value (read-only, never writes), adds a test path and removes it in memory, and compares
/// with the original. The original is printed for the SUMMARY.
#[cfg(windows)]
#[test]
#[ignore = "reads the real machine-wide Userinit value; run by hand"]
#[allow(clippy::print_stderr)]
fn the_real_userinit_value_round_trips_through_the_transforms() {
    let original = sucrose_platform::userinit::current_value().expect("the Userinit value is readable");
    eprintln!("the real Userinit value: {original}");
    let test_path = r"C:\Sucrose-Test\userinit-roundtrip\sucrose.exe";

    assert!(has_userinit(&original), "the real value has a userinit.exe token");
    let added = add_token(&original, test_path).expect("the real value takes a token");
    assert!(has_token(&added, test_path));
    assert!(has_userinit(&added));
    let back = remove_tokens(&added, test_path);

    // The transforms normalise blanks and the trailing comma; what matters is that the tokens are the same.
    let tokens = |value: &str| -> Vec<String> {
        value
            .split(',')
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        tokens(&back),
        tokens(&original),
        "removing the test path leaves the original tokens in order"
    );
    assert_eq!(
        sucrose_platform::userinit::current_value().expect("still readable"),
        original,
        "nothing was written"
    );
}
