//! The readers of system data that go through IOKit and the volume list, on a real Mac or a hosted runner: what each one
//! reads beside what Apple's own tools say. The pure parts are tested inside the crate on every OS.

#![cfg(target_os = "macos")]

use std::io::Write as _;

use sucrose_sysinfo::{GraphicSampler, GraphicTarget, resolve_adapter};

/// One line of a macOS test in the log of CI, straight to the handle of stderr with nothing before the text: the step
/// "Test" runs without `--nocapture`, so the harness keeps what a passing test prints.
fn report(line: std::fmt::Arguments<'_>) {
    writeln!(std::io::stderr(), "{line}").expect("stderr is writable");
}

/// The load of the adapter the Graphic rule would choose is read, or the line says `load=none`. Only a runner whose
/// drivers report no utilization (`SUCROSE_TEST_GPU_LOAD=none`, from the probe's `d_gpu`) may pass without a load. A
/// sample without a load leaves `State` false: no 0 is made up.
#[test]
fn the_graphics_load_of_this_mac_is_read_or_said_to_be_missing() {
    let excused = std::env::var("SUCROSE_TEST_GPU_LOAD").is_ok_and(|value| value == "none");
    let adapters: Vec<GraphicTarget> = sucrose_platform::current()
        .gpu_adapters()
        .into_iter()
        .map(|adapter| GraphicTarget {
            name: adapter.name,
            luid: adapter.luid,
            vendor_id: adapter.vendor_id,
        })
        .collect();

    let Some((target, _)) = resolve_adapter("", &adapters) else {
        report(format_args!("macos system: graphics name=none load=none"));
        assert!(excused, "Metal lists no adapter to measure");
        return;
    };
    let mut sampler = match GraphicSampler::new(&target.luid, &target.name, target.vendor_id) {
        Ok(sampler) => sampler,
        Err(error) => {
            report(format_args!("macos system: graphics name={} load=none", target.name));
            panic!("no accelerator for the adapter of {} listed: {error}", adapters.len());
        }
    };
    let read = sampler.load();
    let load = read.as_ref().ok().copied();
    let text = load.map_or_else(|| "none".to_owned(), |load| load.to_string());
    report(format_args!("macos system: graphics name={} load={text}", target.name));

    assert!(load.is_some() || excused, "no load of the graphics adapter: {read:?}");
    if let Some(load) = load {
        assert!((0.0..=100.0).contains(&load), "{load}");
    }
    let value = sampler.sample();
    assert_eq!(value["State"], load.is_some(), "State says whether a load was read");
    assert_eq!(value["Name"], target.name.as_str());
}
