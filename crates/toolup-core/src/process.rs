//! Running a tool and reading what it prints, with a time limit.

use std::ffi::OsStr;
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
    run_in(program, args, env, None, limit)
}

/// `run_with`, in the directory `dir`: a version manager answers for the directory it runs in.
pub fn run_in(
    program: &Path,
    args: &[String],
    env: &[(String, String)],
    dir: Option<&Path>,
    limit: Duration,
) -> Option<Output> {
    let mut command = command(program);
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let mut child = command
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

/// The process gets a console with no window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A command for `program`. Every process the core starts is built here: Windows opens a console
/// window for each console program a windowed app starts, and this command asks it not to.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    command
}

/// Windows gives each console program a console. A program started from a window has none to
/// share, so Windows opens a new console window for each tool it runs, unless asked not to. These
/// tests run the test binary itself in three parts: the test, the app it starts without a console
/// (as Toolup's window has none), and the tool the app runs, which says what Windows gave it.
#[cfg(all(test, windows))]
pub(crate) mod console {
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleWindow() -> *mut c_void;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsWindowVisible(window: *mut c_void) -> i32;
    }

    /// The part of the test this process plays.
    pub const PART: &str = "TOOLUP_TEST_PART";
    /// The process starts with no console, as a program with a window does.
    const DETACHED_PROCESS: u32 = 0x0000_0008;

    /// What the tool says: whether its console has a window on the screen.
    pub fn window() -> &'static str {
        // SAFETY: both take and return plain values; a null window is not visible.
        let visible = unsafe {
            let window = GetConsoleWindow();
            !window.is_null() && IsWindowVisible(window) != 0
        };
        if visible { "[window]" } else { "[no window]" }
    }

    /// The arguments that run only the test `name`, as the part `part`.
    pub fn args(name: &str) -> Vec<String> {
        [
            name,
            "--exact",
            "--nocapture",
            "--quiet",
            "--test-threads=1",
        ]
        .map(String::from)
        .to_vec()
    }

    /// Runs the test `name` as the app, and returns what its tool said.
    pub fn as_the_app(name: &str) -> String {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(args(name))
            .env(PART, "app")
            .creation_flags(DETACHED_PROCESS)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        for said in ["[no window]", "[window]"] {
            if stdout.contains(said) {
                return said.to_string();
            }
        }
        panic!(
            "the app did not say what its tool got: {stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_tool_the_scan_runs_opens_no_window() {
        const NAME: &str = "process::tests::a_tool_the_scan_runs_opens_no_window";
        match std::env::var(console::PART).as_deref() {
            Ok("tool") => print!("{}", console::window()),
            Ok("app") => {
                let tool = std::env::current_exe().unwrap();
                let env = [(console::PART.to_string(), "tool".to_string())];
                let output = run_with(&tool, &console::args(NAME), &env, Duration::from_secs(60))
                    .expect("the tool ran");
                print!("{}", output.stdout);
            }
            _ => assert_eq!(console::as_the_app(NAME), "[no window]"),
        }
    }
}
