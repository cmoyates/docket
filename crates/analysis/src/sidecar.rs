//! A provider in another process: the Effect orchestrator, on bounded pipes (ADR 0006).
//!
//! Each run gets a fresh process, so a crash or a leak can't reach the next run, and there is
//! nothing to restart. The window never waits for the process: threads do the reading, writing
//! and reaping.

use std::io::{self, BufRead, BufReader, Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use docket_domain::orchestrator::{Greeting, HostMessage};
use docket_domain::protocol::{MAX_MESSAGE_BYTES, PROTOCOL_VERSION, SnapshotRef};
use docket_domain::run::FailureCategory;
use docket_domain::time::UnixMillis;

use crate::context::select;
use crate::provider::{AnalysisProvider, AnalysisRequest, ProviderSession, SessionEvent};

/// How many messages may wait for the window. After that the reader stops, the pipe fills up,
/// and the process has to wait.
const QUEUE_LENGTH: usize = 64;

/// How to start the orchestrator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidecarCommand {
    pub program: PathBuf,
    pub arguments: Vec<String>,
}

/// How long Docket waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidecarLimits {
    /// For the greeting.
    pub greeting: Duration,
    /// For the process to leave after it was asked to.
    pub exit: Duration,
}

impl Default for SidecarLimits {
    fn default() -> Self {
        Self {
            greeting: Duration::from_secs(10),
            exit: Duration::from_secs(2),
        }
    }
}

/// Runs analyses in the orchestrator.
#[derive(Clone, Debug)]
pub struct SidecarProvider {
    command: SidecarCommand,
    limits: SidecarLimits,
}

impl SidecarProvider {
    pub const fn new(command: SidecarCommand, limits: SidecarLimits) -> Self {
        Self { command, limits }
    }

    fn spawn(&self) -> io::Result<Child> {
        let mut command = Command::new(&self.command.program);
        command.args(&self.command.arguments).env_clear();
        // Nothing else of the environment, which may hold credentials.
        for name in ["PATH", "HOME", "TMPDIR"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
    }
}

impl AnalysisProvider for SidecarProvider {
    /// The orchestrator only has the local mock. A greeting that says otherwise ends the run.
    fn sends_code_elsewhere(&self) -> bool {
        false
    }

    fn start(&self, request: AnalysisRequest<'_>, _now: UnixMillis) -> Box<dyn ProviderSession> {
        let context = select(request.change);
        tracing::info!(
            event = "provider.request",
            run_id = request.run_id.as_str(),
            files = context.files.len(),
            redacted_lines = context.redacted_lines,
        );
        let analyze = HostMessage::Analyze {
            review_id: request.review_id.clone(),
            run_id: request.run_id.clone(),
            snapshot: SnapshotRef {
                base_sha: request.change.snapshot.base.clone(),
                head_sha: request.change.snapshot.head.clone(),
            },
            files: context.files,
        };
        let started = self.spawn().and_then(|mut child| {
            let stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
            let stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
            let (sender, lines) = mpsc::sync_channel(QUEUE_LENGTH);
            thread::spawn(move || read_lines(BufReader::new(stdout), &sender));
            Ok((child, stdin, lines))
        });
        match started {
            Ok((child, stdin, lines)) => Box::new(SidecarSession {
                process: Process {
                    child: Some(child),
                    patience: self.limits.exit,
                },
                writer: Writer::new(stdin),
                lines,
                state: State::Greeting {
                    deadline: Instant::now() + self.limits.greeting,
                    request: Box::new(analyze),
                },
            }),
            Err(error) => {
                tracing::warn!(event = "provider.spawn-failed", kind = ?error.kind());
                Box::new(Unavailable { reported: false })
            }
        }
    }
}

/// Passes on each line, or the reason why there won't be another.
fn read_lines(mut reader: impl BufRead, sender: &SyncSender<Line>) {
    loop {
        let mut line = Vec::new();
        // One byte over the limit shows that the line is too long, without reading the rest.
        let limit = MAX_MESSAGE_BYTES as u64 + 2;
        let read = reader.by_ref().take(limit).read_until(b'\n', &mut line);
        let complete = line.pop_if(|byte| *byte == b'\n').is_some();
        let message = match read {
            Ok(0) | Err(_) => Line::End,
            Ok(_) if complete => Line::Text(line),
            Ok(_) if line.len() > MAX_MESSAGE_BYTES => Line::TooLong(line),
            // The process died in the middle of a line.
            Ok(_) => Line::End,
        };
        let last = !matches!(message, Line::Text(_));
        if sender.send(message).is_err() || last {
            return;
        }
    }
}

enum Line {
    Text(Vec<u8>),
    TooLong(Vec<u8>),
    End,
}

/// Writes on its own thread, since a process that doesn't read would block the writer.
#[derive(Debug)]
struct Writer(Option<mpsc::Sender<HostMessage>>);

impl Writer {
    fn new(mut stdin: ChildStdin) -> Self {
        let (sender, messages) = mpsc::channel::<HostMessage>();
        thread::spawn(move || {
            for message in messages {
                let Ok(mut line) = serde_json::to_vec(&message) else {
                    return;
                };
                line.push(b'\n');
                if stdin.write_all(&line).and_then(|()| stdin.flush()).is_err() {
                    return;
                }
            }
            // Dropping stdin tells the process that nothing more will come.
        });
        Self(Some(sender))
    }

    fn send(&self, message: HostMessage) {
        if let Some(sender) = &self.0 {
            // A writer that is gone means that the process is too, which the reader reports.
            sender.send(message).ok();
        }
    }

    fn close(&mut self) {
        self.0 = None;
    }
}

/// A child that never outlives its session by more than its patience, and never becomes a zombie.
#[derive(Debug)]
struct Process {
    child: Option<Child>,
    patience: Duration,
}

impl Drop for Process {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let deadline = Instant::now() + self.patience;
        thread::spawn(move || {
            while Instant::now() < deadline {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }
                thread::sleep(Duration::from_millis(20));
            }
            child.kill().ok();
            child.wait().ok();
        });
    }
}

enum State {
    Greeting {
        deadline: Instant,
        request: Box<HostMessage>,
    },
    Running,
    Over,
}

struct SidecarSession {
    // Dropped first, which closes the pipe and lets the process leave by itself.
    writer: Writer,
    lines: Receiver<Line>,
    state: State,
    process: Process,
}

impl std::fmt::Debug for SidecarSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SidecarSession")
            .field("process", &self.process)
            .finish_non_exhaustive()
    }
}

/// Checks the first line. The text of a refused greeting is not kept.
fn greeting_problem(line: &[u8]) -> Option<FailureCategory> {
    match serde_json::from_slice::<Greeting>(line) {
        Err(_) => Some(FailureCategory::Protocol),
        Ok(greeting) if !PROTOCOL_VERSION.accepts(greeting.protocol_version) => {
            Some(FailureCategory::Protocol)
        }
        // There is no way yet to ask the reviewer for consent.
        Ok(greeting) if greeting.sends_code_elsewhere => Some(FailureCategory::Rejected),
        Ok(_) => None,
    }
}

impl SidecarSession {
    fn end(&mut self, category: FailureCategory) -> SessionEvent {
        self.state = State::Over;
        self.writer.close();
        SessionEvent::Closed(category)
    }

    fn take(&mut self, line: Line) -> Option<SessionEvent> {
        match (std::mem::replace(&mut self.state, State::Over), line) {
            (State::Greeting { request, .. }, Line::Text(text)) => {
                if let Some(category) = greeting_problem(&text) {
                    return Some(self.end(category));
                }
                self.writer.send(*request);
                self.state = State::Running;
                None
            }
            // The intake refuses a line that is too long, with the right message.
            (State::Running, Line::Text(text) | Line::TooLong(text)) => {
                self.state = State::Running;
                Some(SessionEvent::Message(text))
            }
            (State::Greeting { .. }, Line::TooLong(_)) => Some(self.end(FailureCategory::Protocol)),
            (State::Greeting { .. } | State::Running, Line::End) => {
                Some(self.end(FailureCategory::Unavailable))
            }
            (State::Over, _) => None,
        }
    }
}

impl ProviderSession for SidecarSession {
    fn poll(&mut self, _now: UnixMillis) -> Vec<SessionEvent> {
        let mut events = Vec::new();
        while events.len() < QUEUE_LENGTH && !matches!(self.state, State::Over) {
            let line = match self.lines.try_recv() {
                Ok(line) => line,
                Err(TryRecvError::Disconnected) => Line::End,
                Err(TryRecvError::Empty) => {
                    if let State::Greeting { deadline, .. } = &self.state
                        && Instant::now() >= *deadline
                    {
                        events.push(self.end(FailureCategory::Timeout));
                    }
                    break;
                }
            };
            events.extend(self.take(line));
        }
        events
    }

    fn cancel(&mut self) {
        self.writer.send(HostMessage::Cancel);
        self.writer.close();
        self.state = State::Over;
    }
}

/// Stands in for a process that didn't start.
#[derive(Debug)]
struct Unavailable {
    reported: bool,
}

impl ProviderSession for Unavailable {
    fn poll(&mut self, _now: UnixMillis) -> Vec<SessionEvent> {
        if std::mem::replace(&mut self.reported, true) {
            Vec::new()
        } else {
            vec![SessionEvent::Closed(FailureCategory::Unavailable)]
        }
    }

    fn cancel(&mut self) {
        self.reported = true;
    }
}
