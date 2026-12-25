//! Opens the native window. Rune's tooling flags (`--snap out.png`, `--tree out.json`,
//! `--script steps.json`, `--scene name`, `--size WxH`) draw the same views without one.

use std::io::Write as _;
use std::process::ExitCode;

use docket_desktop_host::options::Options;
use docket_desktop_host::{app, banner, diagnostics, start_journal};

fn main() -> ExitCode {
    let mut options = match Options::parse(rune::extra_args().iter().cloned()) {
        Ok(options) => options,
        Err(problem) => {
            report(&problem.to_string());
            return ExitCode::from(2);
        }
    };
    if options.diagnostics {
        let report = format!("{:#}\n", diagnostics(&options.data_folder));
        let written = std::io::stdout().write_all(report.as_bytes());
        return if written.is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    if let Err(error) = start_journal(&options.data_folder) {
        report(&format!(
            "Docket can't write its log, and goes on without: {error}"
        ));
    }
    tracing::info!(event = "app.start", build = banner());
    // The same flags that `rune` takes out of `extra_args`.
    options.headless = std::env::args_os().any(|argument| {
        let argument = argument.to_string_lossy();
        let flag = argument.split('=').next().unwrap_or_default();
        matches!(flag, "--snap" | "--tree" | "--script")
    });
    app::spec(options).run();
    ExitCode::SUCCESS
}

#[expect(
    clippy::print_stderr,
    reason = "the terminal is the only place to report a problem before there is a window"
)]
fn report(problem: &str) {
    eprintln!("{problem}");
}
