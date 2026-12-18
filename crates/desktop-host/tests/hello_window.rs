//! V03.1: the smallest native Rune app, exercised through Rune's headless runtime (no window).

use docket_desktop_host::hello::{HelloState, view};
use rune::{Env, Runtime};

const ENV: Env = Env {
    system_dark: false,
    scale: 1.0,
};

fn runtime(size: (f32, f32)) -> Runtime<HelloState> {
    let mut runtime = Runtime::new(HelloState, view, size, ENV);
    runtime.frame(0.0);
    runtime
}

#[test]
fn renders_the_title_and_subtitle() {
    let runtime = runtime((640.0, 400.0));
    assert!(runtime.find("hello/title").is_some(), "title is laid out");
    assert!(
        runtime.find("hello/subtitle").is_some(),
        "subtitle is laid out"
    );
}

#[test]
fn the_panel_fills_the_window_width_and_follows_a_resize() {
    let mut runtime = runtime((640.0, 400.0));
    let width = |runtime: &Runtime<HelloState>| {
        runtime
            .presented("hello/panel")
            .expect("panel is presented")
            .0[2]
    };
    assert!((width(&runtime) - 640.0).abs() < 0.5);

    runtime.set_viewport((900.0, 500.0), 1.0);
    runtime.frame(1.0 / 60.0);
    assert!((width(&runtime) - 900.0).abs() < 0.5);
}
