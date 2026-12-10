//! Running a tool and reading what it prints, with a time limit.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Output {
    pub stdout: String,
    pub stderr: String,
}

/// Runs `program` and waits for it at most `limit`. `None` when it cannot start or runs longer:
/// a tool that waits for input must not hold up the scan.
pub fn run(program: &Path, args: &[String], limit: Duration) -> Option<Output> {
    run_with(program, args, &[], limit)
}

/// `run`, with `env` added to the environment of this program.
pub fn run_with(
    program: &Path,
    args: &[String],
    env: &[(String, String)],
    limit: Duration,
) -> Option<Output> {
    let mut child = Command::new(program)
        .args(args)
        .envs(env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let read = |mut pipe: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let stdout = read(Box::new(child.stdout.take()?));
    let stderr = read(Box::new(child.stderr.take()?));

    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            // The readers end when the pipes close. A grandchild may keep them open, so do not
            // wait for them here.
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    Some(Output {
        stdout: stdout.join().ok()?,
        stderr: stderr.join().ok()?,
    })
}
