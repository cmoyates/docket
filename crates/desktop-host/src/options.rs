//! Docket's own command line, after Rune has taken its flags.

use std::path::{Path, PathBuf};

use docket_analysis::{MockBehavior, SidecarCommand};
use docket_domain::text::Title;
use docket_workspace::NewReview;

/// How to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Where reviews and logs are kept.
    pub data_folder: PathBuf,
    /// What to open first, instead of the inbox.
    pub first: Option<First>,
    /// `None` follows the system.
    pub dark: Option<bool>,
    /// How the built-in mock provider behaves.
    pub mock: MockBehavior,
    /// The orchestrator to use instead of the built-in mock provider.
    pub orchestrator: Option<PathBuf>,
    /// Print a report about this installation instead of opening a window.
    pub diagnostics: bool,
    /// Rune draws without a window, on a clock that doesn't wait for other threads.
    pub headless: bool,
}

/// What to open first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum First {
    Demo,
    Change(NewReview),
}

/// The command line can't be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum InvalidOptions {
    #[error("unknown option {0}\n\n{USAGE}")]
    Unknown(String),
    #[error("{0} needs a value\n\n{USAGE}")]
    MissingValue(&'static str),
    #[error("{value} is not a value for {option}\n\n{USAGE}")]
    InvalidValue { option: &'static str, value: String },
    #[error("--repository and --head go together\n\n{USAGE}")]
    IncompleteChange,
    #[error("there is no home folder; pass --data-folder")]
    NoHome,
}

const USAGE: &str = "\
Usage: docket-desktop-host [options]

  --demo                 open the synthetic pull request
  --repository FOLDER    review a change in a local repository:
    --head REF             the branch or commit with the change
    --target REF           the branch it is meant for (default: main)
  --data-folder FOLDER   where Docket keeps reviews and logs (default: ~/.docket)
  --diagnostics          print a report without private data, to read and then share
  --theme light|dark     instead of the system's
  --mock BEHAVIOR        how the demo's analysis goes: normal, fail, stall,
                         crash, nonsense, flood, repeat or bad-panel
  --orchestrator FILE    run analyses in this program instead: packages/orchestrator/src/main.ts
                         (needs bun), or the output of `just build-orchestrator`";

impl Options {
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self, InvalidOptions> {
        let mut arguments = arguments.into_iter();
        let (mut data_folder, mut dark, mut mock) = (None, None, MockBehavior::Normal);
        let (mut orchestrator, mut diagnostics) = (None, false);
        let (mut demo, mut repository, mut head) = (false, None, None);
        let mut target = "main".to_owned();
        while let Some(argument) = arguments.next() {
            let mut value = |option| arguments.next().ok_or(InvalidOptions::MissingValue(option));
            match argument.as_str() {
                "--demo" => demo = true,
                "--diagnostics" => diagnostics = true,
                "--repository" => repository = Some(PathBuf::from(value("--repository")?)),
                "--head" => head = Some(value("--head")?),
                "--target" => target = value("--target")?,
                "--data-folder" => data_folder = Some(PathBuf::from(value("--data-folder")?)),
                "--theme" => dark = Some(parse_theme(value("--theme")?)?),
                "--orchestrator" => orchestrator = Some(PathBuf::from(value("--orchestrator")?)),
                "--mock" => mock = parse_mock(value("--mock")?)?,
                _ => return Err(InvalidOptions::Unknown(argument)),
            }
        }
        let first = match (repository, head) {
            (Some(repository), Some(head)) => Some(First::Change(NewReview {
                title: Title::new(format!("Changes in {head}")).map_err(|_| {
                    InvalidOptions::InvalidValue {
                        option: "--head",
                        value: head.clone(),
                    }
                })?,
                repository,
                target,
                head,
            })),
            (None, None) => demo.then_some(First::Demo),
            _ => return Err(InvalidOptions::IncompleteChange),
        };
        Ok(Self {
            data_folder: match data_folder {
                Some(folder) => folder,
                None => std::env::home_dir()
                    .ok_or(InvalidOptions::NoHome)?
                    .join(".docket"),
            },
            first,
            dark,
            mock,
            orchestrator,
            diagnostics,
            headless: false,
        })
    }
}

/// How to start the orchestrator in `file`: a TypeScript file needs Bun, anything else is a
/// program.
pub(crate) fn orchestrator_command(file: &Path) -> SidecarCommand {
    if file.extension().is_some_and(|extension| extension == "ts") {
        SidecarCommand {
            program: PathBuf::from("bun"),
            arguments: vec![file.to_string_lossy().into_owned()],
        }
    } else {
        SidecarCommand {
            program: file.to_owned(),
            arguments: Vec::new(),
        }
    }
}

fn parse_theme(value: String) -> Result<bool, InvalidOptions> {
    match value.as_str() {
        "dark" => Ok(true),
        "light" => Ok(false),
        _ => Err(InvalidOptions::InvalidValue {
            option: "--theme",
            value,
        }),
    }
}

/// Faults strike at the eighth event: evidence is in, findings are not.
fn parse_mock(value: String) -> Result<MockBehavior, InvalidOptions> {
    Ok(match value.as_str() {
        "normal" => MockBehavior::Normal,
        "fail" => MockBehavior::FailsAt(8),
        "stall" => MockBehavior::StallsAt(8),
        "crash" => MockBehavior::CrashesAt(8),
        "nonsense" => MockBehavior::TalksNonsenseAt(8),
        "flood" => MockBehavior::FloodsAt(8),
        "repeat" => MockBehavior::RepeatsItself,
        "bad-panel" => MockBehavior::BreaksItsPanel,
        _ => {
            return Err(InvalidOptions::InvalidValue {
                option: "--mock",
                value,
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{First, InvalidOptions, Options};

    fn parse(arguments: &[&str]) -> Result<Options, InvalidOptions> {
        let folder = ["--data-folder", "/tmp/docket"];
        Options::parse(
            folder
                .iter()
                .chain(arguments)
                .map(|text| (*text).to_owned()),
        )
    }

    #[test]
    fn a_change_needs_a_repository_and_a_head() {
        assert_eq!(
            parse(&["--repository", "."]),
            Err(InvalidOptions::IncompleteChange)
        );
        let options = parse(&["--repository", ".", "--head", "topic"]).expect("valid");
        assert!(matches!(options.first, Some(First::Change(change)) if change.target == "main"));
    }

    #[test]
    fn mistakes_are_named() {
        assert_eq!(
            parse(&["--demmo"]),
            Err(InvalidOptions::Unknown("--demmo".to_owned()))
        );
        assert_eq!(
            parse(&["--theme"]),
            Err(InvalidOptions::MissingValue("--theme"))
        );
        assert!(parse(&["--theme", "pink"]).is_err());
    }
}
