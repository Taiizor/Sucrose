## Deferred Items

- Flaky test `service::tests::the_cycling_input_comes_from_the_library_and_the_monitors_and_is_kept_until_the_library_changes` (apps/sucrose/src/service.rs)
  status: open
  **What:** found by plan 05-70; failed once in `cargo xtask ci` and in 2 of 5 reruns alone, passed in a full workspace run. After a third theme folder is added the cycling input still lists two themes (`["main", "other"]` instead of three), so the cycling cache did not notice the new folder, probably because the library folder's modified time did not change within the filesystem's resolution. 05-70 touched nothing in apps/sucrose.
