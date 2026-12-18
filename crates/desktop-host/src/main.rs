//! Opens the native window. Rune's tooling flags (`--snap out.png`, `--tree out.json`,
//! `--size WxH`) render the same view headlessly instead.

use docket_desktop_host::hello::{HelloState, view};
use rune::AppSpec;

fn main() {
    rune::run(AppSpec::new(
        "Docket",
        (640.0, 400.0),
        HelloState::default,
        view,
    ));
}
