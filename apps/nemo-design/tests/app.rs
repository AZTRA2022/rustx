//! The editor driven from outside: the real application on `--scenario=nemo`
//! (`assets/scenario.js`), and what the page reported.

mod common;

use common::scenario;

#[test]
fn the_graph_the_tabs_the_history_the_timeline_and_the_export_work() {
    let report = scenario("nemo");
    let get = |key: &str| report.get(key);
    assert_eq!(get("tabs"), "3", "{}", report.raw());
    assert_eq!(get("cards"), "4", "{}", report.raw());
    assert_eq!(get("tabs_after_new"), "4", "{}", report.raw());
    // An idea that names a model of the library changes it, and Undo and Redo walk back and forth.
    assert_eq!(get("fox_after_idea"), "true", "{}", report.raw());
    assert_eq!(get("robot_after_undo"), "true", "{}", report.raw());
    assert_eq!(get("fox_after_redo"), "true", "{}", report.raw());
    // A card moves, a wire goes, a setting is added.
    assert_eq!(get("card_moved"), "true", "{}", report.raw());
    assert_eq!(get("wires"), "2", "{}", report.raw());
    assert_eq!(get("wires_after_remove"), "1", "{}", report.raw());
    assert_eq!(get("light_row"), "true", "{}", report.raw());
    // Play moves the playhead.
    assert_eq!(get("playing"), "true", "{}", report.raw());
    assert_eq!(get("playhead"), "true", "{}", report.raw());
    // The viewport is three.js on WebGL. Where the machine gives a WebGL
    // context (or RUSTX_EXPECT_WEBGL=1 says it must), the viewport has to
    // exist and to have drawn: more than one colour read back from it.
    // Without this, a machine with no WebGL and a viewport that broke
    // looked the same: the test passed on both.
    let expected = std::env::var("RUSTX_EXPECT_WEBGL").is_ok_and(|v| v == "1");
    if expected {
        assert_eq!(
            get("webgl_available"),
            "true",
            "RUSTX_EXPECT_WEBGL=1 but no WebGL context:\n{}",
            report.raw()
        );
    }
    if get("webgl_available") == "true" {
        assert_ne!(
            get("webgl_viewports"),
            "0",
            "WebGL works here but the viewport has no WebGL canvas:\n{}",
            report.raw()
        );
        assert!(
            get("webgl_colours").parse::<u32>().unwrap_or(0) > 1,
            "WebGL works here but the viewport drew nothing (one colour):\n{}",
            report.raw()
        );
    }
    // The export is recorded for real where the engine can record and the
    // machine gives WebGL, and written through the native.
    if !report.raw().contains("no MediaRecorder") && !report.raw().contains("no WebGL") {
        assert_eq!(get("export_ext"), "webm", "{}", report.raw());
        assert!(
            get("export_bytes").parse::<u64>().unwrap_or(0) > 10_000,
            "{}",
            report.raw()
        );
    }
    assert_eq!(get("done"), "yes", "{}", report.raw());
}
