//! Times a large review, headless: `just bench-review`. One JSON object goes to stdout.
//!
//! The times cover Git, parsing, layout and input. They leave out the GPU and the display, so
//! they are not what a window feels like.

use std::error::Error;
use std::io::Write as _;
use std::time::{Duration, Instant};

use docket_desktop_host::app;
use docket_desktop_host::options::{First, Options};
use docket_domain::text::Title;
use docket_fixtures::{RepositoryBuilder, TreeFile};
use docket_workspace::NewReview;
use rune::{Env, Key, KeyEvent, Mods};
use serde_json::json;

const FRAMES: usize = 120;

/// A TypeScript file of `functions` functions, five lines each.
fn file(functions: usize, version: &str) -> String {
    let functions: Vec<String> = (0..functions)
        .map(|index| {
            format!(
                "export function step{index}(input: Input): Output {{\n  requireInput(input);\n  \
                 const value = transform(input, \"{version}\");\n  return save(value);\n}}\n"
            )
        })
        .collect();
    functions.concat()
}

fn milliseconds(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 10_000.0).round() / 10.0
}

/// The 50th and 95th percentile and the maximum.
fn spread(mut times: Vec<Duration>) -> serde_json::Value {
    times.sort_unstable();
    let at = |percent: usize| {
        let position = (times.len() * percent / 100).min(times.len().saturating_sub(1));
        times.get(position).copied().unwrap_or_default()
    };
    json!({ "p50": milliseconds(at(50)), "p95": milliseconds(at(95)), "max": milliseconds(at(100)) })
}

fn measure(files: usize, functions: usize) -> Result<serde_json::Value, Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let repository = folder.path().join("large.git");
    let mut builder = RepositoryBuilder::create(&repository)?;
    let paths: Vec<String> = (0..files)
        .map(|index| format!("src/file{index}.ts"))
        .collect();
    let mut commit = |version, parent: Option<&str>| {
        let text = file(functions, version);
        let tree: Vec<TreeFile<'_>> = paths
            .iter()
            .map(|path| TreeFile {
                path,
                content: text.as_bytes(),
            })
            .collect();
        builder.commit(version, parent, &tree)
    };
    let base = commit("one", None)?;
    let head = commit("two", Some(&base))?;

    let options = Options {
        data_folder: folder.path().join("data"),
        first: Some(First::Change(NewReview {
            title: Title::new("Large change")?,
            repository,
            target: base,
            head,
        })),
        dark: Some(false),
        mock: docket_analysis::MockBehavior::Normal,
        orchestrator: None,
        diagnostics: false,
        headless: false,
    };
    let start = Instant::now();
    let mut window = app::spec(options).headless_runtime((1360.0, 860.0), Env::new(false, 1.0));
    let opened = start.elapsed();
    let start = Instant::now();
    window.frame(0.0);
    let first_frame = start.elapsed();

    // The breakdown is read on its own thread.
    let start = Instant::now();
    window.state.finish_reading();
    let breakdown = opened + start.elapsed();
    let start = Instant::now();
    window.frame(0.0);
    let breakdown_frame = start.elapsed();

    let mut press = |key: Key| {
        let start = Instant::now();
        window.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        window.frame(1.0 / 60.0);
        start.elapsed()
    };
    let items: Vec<Duration> = (0..FRAMES).map(|_| press(Key::Down)).collect();
    press(Key::Enter);
    let scrolling: Vec<Duration> = (0..FRAMES).map(|_| press(Key::PageDown)).collect();
    let jumping: Vec<Duration> = (0..files.min(FRAMES))
        .map(|_| press(Key::Text("]".to_owned())))
        .collect();

    let start = Instant::now();
    press(Key::Text("s".to_owned()));
    let mut frames = Vec::new();
    while window.state.is_analyzing() && start.elapsed() < Duration::from_secs(60) {
        let frame = Instant::now();
        window.frame(0.1);
        frames.push(frame.elapsed());
        std::thread::sleep(Duration::from_millis(2));
    }
    let analysis = start.elapsed();
    let selecting: Vec<Duration> = (0..20)
        .map(|_| {
            let start = Instant::now();
            window.key(KeyEvent {
                key: Key::Text("j".to_owned()),
                mods: Mods::default(),
            });
            window.frame(1.0 / 60.0);
            start.elapsed()
        })
        .collect();
    Ok(json!({
        "files": files,
        "lines_in_files": files * functions * 5,
        "changed_lines": files * functions * 2,
        "open_ms": milliseconds(opened),
        "first_frame_ms": milliseconds(first_frame),
        "breakdown_ms": milliseconds(breakdown),
        "breakdown_frame_ms": milliseconds(breakdown_frame),
        "next_change_ms": spread(items),
        "page_down_ms": spread(scrolling),
        "next_file_ms": spread(jumping),
        "analysis_ms": milliseconds(analysis),
        "frame_while_analyzing_ms": spread(frames),
        "next_finding_ms": spread(selecting),
    }))
}

fn main() -> Result<(), Box<dyn Error>> {
    let report = json!({
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        // One very long file, a wide change, and a change of ordinary size.
        "runs": [measure(1, 2_000)?, measure(200, 50)?, measure(10, 20)?],
    });
    writeln!(std::io::stdout(), "{report:#}")?;
    Ok(())
}
