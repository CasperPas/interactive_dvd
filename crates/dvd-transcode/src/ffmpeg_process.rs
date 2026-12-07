//! Running ffmpeg/ffprobe as subprocesses: argument vectors only (no
//! shell), a working directory for short relative paths, progress parsed
//! from stdout, the tail of stderr kept for errors, and cancellation by
//! killing the process. Every child is started with `tool_command`, which
//! hides its console window, so the cancel path is the only way it stops.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{Result, TranscodeError};
use crate::job_events::CancelToken;
use crate::progress_parser::{FfmpegProgress, ProgressParser};
use crate::tool_command::tool_command;

/// stderr lines kept for the error message of a failed run.
const STDERR_TAIL: usize = 12;
/// How often a running process is checked for exit and cancellation.
const POLL: Duration = Duration::from_millis(100);

/// Runs `program args` in `cwd`, calling `on_progress` for every
/// `-progress` block. Kills the process and returns `Cancelled` when
/// `cancel` fires.
pub fn run_ffmpeg(
    program: &Path,
    args: &[String],
    cwd: &Path,
    cancel: &CancelToken,
    on_progress: &mut dyn FnMut(&FfmpegProgress),
) -> Result<()> {
    cancel.check()?;
    let mut child = spawn(program, args, cwd)?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = thread::spawn(move || {
        let Some(out) = stdout else { return };
        let mut parser = ProgressParser::new();
        for line in BufReader::new(out)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Some(p) = parser.feed(&line) {
                let _ = tx.send(p);
            }
        }
    });
    let tail = thread::spawn(move || stderr_tail(stderr));
    let status = loop {
        while let Ok(p) = rx.try_recv() {
            on_progress(&p);
        }
        if cancel.is_cancelled() {
            stop(child, reader, tail);
            return Err(TranscodeError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(POLL),
            Err(e) => {
                stop(child, reader, tail);
                return Err(process_error(program, "wait failed", e.to_string()));
            }
        }
    };
    let _ = reader.join();
    rx.try_iter().for_each(|p| on_progress(&p));
    let detail = tail.join().unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(process_error(program, &status.to_string(), detail))
    }
}

/// Runs `program args` in `cwd` to completion and returns its stdout. Kills
/// the process and returns `Cancelled` when `cancel` fires, as `run_ffmpeg` does.
pub fn run_capture(
    program: &Path,
    args: &[String],
    cwd: &Path,
    cancel: &CancelToken,
) -> Result<Vec<u8>> {
    run_capture_limited(program, args, cwd, cancel, None)
}

/// [`run_capture`] with a time limit: a process still running after `limit`
/// is killed and reaped, and the run fails with `TimedOut`.
pub fn run_capture_limited(
    program: &Path,
    args: &[String],
    cwd: &Path,
    cancel: &CancelToken,
    limit: Option<Duration>,
) -> Result<Vec<u8>> {
    cancel.check()?;
    let started = Instant::now();
    let mut child = spawn(program, args, cwd)?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut out) = stdout {
            let _ = out.read_to_end(&mut bytes);
        }
        bytes
    });
    let tail = thread::spawn(move || stderr_tail(stderr));
    let status = loop {
        if cancel.is_cancelled() {
            stop(child, reader, tail);
            return Err(TranscodeError::Cancelled);
        }
        if limit.is_some_and(|l| started.elapsed() >= l) {
            stop(child, reader, tail);
            return Err(TranscodeError::TimedOut {
                tool: tool_name(program),
                seconds: limit.map_or(0, |l| l.as_secs()),
            });
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(POLL),
            Err(e) => {
                stop(child, reader, tail);
                return Err(process_error(program, "wait failed", e.to_string()));
            }
        }
    };
    let bytes = reader.join().unwrap_or_default();
    if status.success() {
        return Ok(bytes);
    }
    let detail = tail.join().unwrap_or_default();
    Err(process_error(program, &status.to_string(), detail))
}

fn spawn(program: &Path, args: &[String], cwd: &Path) -> Result<Child> {
    tool_command(program)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| process_error(program, "cannot start", e.to_string()))
}

/// Kills and reaps `child`, then joins its pipe readers (they end once the
/// child's pipes close), so no process or thread outlives the run.
fn stop<T>(mut child: Child, reader: thread::JoinHandle<T>, tail: thread::JoinHandle<String>) {
    let _ = child.kill();
    let _ = child.wait();
    let _ = reader.join();
    let _ = tail.join();
}

fn stderr_tail(stderr: Option<impl Read>) -> String {
    let Some(err) = stderr else {
        return String::new();
    };
    let mut lines = VecDeque::with_capacity(STDERR_TAIL);
    for line in BufReader::new(err)
        .lines()
        .map_while(std::result::Result::ok)
    {
        if lines.len() == STDERR_TAIL {
            lines.pop_front();
        }
        lines.push_back(line);
    }
    Vec::from(lines).join(" | ")
}

fn process_error(program: &Path, status: &str, detail: String) -> TranscodeError {
    TranscodeError::Process {
        tool: tool_name(program),
        status: status.to_owned(),
        detail,
    }
}

/// The program's file name without its extension (`ffmpeg`, `ffprobe`).
fn tool_name(program: &Path) -> String {
    program.file_stem().map_or_else(
        || program.display().to_string(),
        |s| s.to_string_lossy().into_owned(),
    )
}
