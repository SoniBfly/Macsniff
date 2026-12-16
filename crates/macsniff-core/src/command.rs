//! Allowlisted process runner — no shell, bounded timeout, captured stdout/stderr.

use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error("failed to start {program}: {source}")]
    Start {
        program: String,
        source: std::io::Error,
    },
    #[error("{program} timed out after {timeout:?}")]
    Timeout { program: String, timeout: Duration },
    #[error("{program} exited with status {status}: {stderr}")]
    Status {
        program: String,
        status: String,
        stderr: String,
    },
    #[error("{program} I/O error: {source}")]
    Io {
        program: String,
        source: std::io::Error,
    },
}

/// Run an absolute-path program with explicit args (no shell).
pub fn run(program: &str, args: &[&str], timeout: Duration) -> Result<String, CommandError> {
    run_with_env(program, args, &[], timeout)
}

/// Like [`run`], with extra environment variables for the child.
pub fn run_with_env(
    program: &str,
    args: &[&str],
    env: &[(&str, &str)],
    timeout: Duration,
) -> Result<String, CommandError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command.spawn().map_err(|source| CommandError::Start {
        program: program.to_owned(),
        source,
    })?;

    let status = match child.wait_timeout(timeout) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CommandError::Timeout {
                program: program.to_owned(),
                timeout,
            });
        }
        Err(source) => {
            let _ = child.kill();
            return Err(CommandError::Io {
                program: program.to_owned(),
                source,
            });
        }
    };

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    if let Some(mut out) = child.stdout.take() {
        std::io::Read::read_to_end(&mut out, &mut stdout).map_err(|source| CommandError::Io {
            program: program.to_owned(),
            source,
        })?;
    }
    if let Some(mut err) = child.stderr.take() {
        std::io::Read::read_to_end(&mut err, &mut stderr).map_err(|source| CommandError::Io {
            program: program.to_owned(),
            source,
        })?;
    }

    if !status.success() {
        return Err(CommandError::Status {
            program: program.to_owned(),
            status: status.to_string(),
            stderr: String::from_utf8_lossy(&stderr).trim().to_owned(),
        });
    }

    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

/// Like [`run`], but returns stdout even when the process exits non-zero.
/// Used for tools such as smartctl that encode warnings in the exit status
/// while still printing usable JSON on stdout.
pub fn run_stdout(program: &str, args: &[&str], timeout: Duration) -> Result<String, CommandError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| CommandError::Start {
            program: program.to_owned(),
            source,
        })?;

    match child.wait_timeout(timeout) {
        Ok(Some(_)) => {}
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CommandError::Timeout {
                program: program.to_owned(),
                timeout,
            });
        }
        Err(source) => {
            let _ = child.kill();
            return Err(CommandError::Io {
                program: program.to_owned(),
                source,
            });
        }
    }

    let mut stdout = Vec::new();
    if let Some(mut out) = child.stdout.take() {
        std::io::Read::read_to_end(&mut out, &mut stdout).map_err(|source| CommandError::Io {
            program: program.to_owned(),
            source,
        })?;
    }
    let text = String::from_utf8_lossy(&stdout).into_owned();
    if text.trim().is_empty() {
        let mut stderr = Vec::new();
        if let Some(mut err) = child.stderr.take() {
            let _ = std::io::Read::read_to_end(&mut err, &mut stderr);
        }
        return Err(CommandError::Status {
            program: program.to_owned(),
            status: "empty stdout".to_owned(),
            stderr: String::from_utf8_lossy(&stderr).trim().to_owned(),
        });
    }
    Ok(text)
}
