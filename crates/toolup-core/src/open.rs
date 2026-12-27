//! Opening an installed tool: its app when it is one, else its command in a terminal window. A
//! command the catalog calls a session to work in runs there. Any other waits at the prompt for its
//! arguments and the user's Return: most print their help without them, or wait for input. macOS
//! only so far.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, Platform};
use crate::machine::Machine;
use crate::scan::{Instance, Report};
use crate::{process, store};

/// macOS's own opener. A window from the Dock has a short PATH, so it is named in full.
const OPENER: &str = "/usr/bin/open";

/// What zsh reads first in the window that shows a command at the prompt (`typing`), from a
/// directory that is ZDOTDIR until this file gives the user's own back. zsh then finds the user's
/// other files where they are. At the first prompt, the command goes into the line editor.
const ZSHENV: &str = r#"# Written by Toolup.
if [[ -n ${TOOLUP_ZDOTDIR+set} ]]; then
  export ZDOTDIR="$TOOLUP_ZDOTDIR"
  unset TOOLUP_ZDOTDIR
else
  unset ZDOTDIR
fi
if [[ -r "${ZDOTDIR-$HOME}/.zshenv" ]]; then
  source "${ZDOTDIR-$HOME}/.zshenv"
fi
toolup_type() {
  emulate -L zsh
  builtin print -rz -- "$TOOLUP_LINE"
  unset TOOLUP_LINE
  precmd_functions=(${precmd_functions:#toolup_type})
  unfunction toolup_type
}
typeset -ga precmd_functions
precmd_functions+=(toolup_type)
"#;

/// What opening an installation does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "with", rename_all = "lowercase")]
pub enum Opening {
    /// Opens the app at `path`, a bundle.
    App { path: PathBuf },
    /// Shows the command in a new terminal window: running when the catalog calls it a session
    /// (`Tool::terminal`), else at the prompt.
    Terminal,
}

/// The installation a request to open names, by its place in the report.
#[derive(Debug, Clone, Deserialize)]
pub struct Request {
    pub tool: String,
    pub instance: usize,
}

/// What opening `instance` of the tool or package `name` does. `None`: Toolup does not open it.
pub(crate) fn opening(name: &str, instance: &Instance, platform: Platform) -> Option<Opening> {
    if platform != Platform::Macos {
        return None;
    }
    let command = instance.path.as_ref()?;
    // The outermost bundle: an app keeps helper apps inside its own. A command of another app's
    // is not that app: Xcode's `git` does not open Xcode.
    let bundle = instance.real_path.as_ref().and_then(|real| {
        let bundles = real.ancestors().filter(|dir| {
            dir.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        });
        bundles.last()
    });
    let own = |bundle: &&Path| {
        let stem = bundle.file_stem().unwrap_or_default().to_string_lossy();
        instance.cask || stem.eq_ignore_ascii_case(name)
    };
    if let Some(bundle) = bundle.filter(own) {
        return Some(Opening::App {
            path: bundle.to_path_buf(),
        });
    }
    command.is_absolute().then_some(Opening::Terminal)
}

/// Opens the installation `request` names. Returns once macOS took the request, not when the tool
/// ends.
pub fn open(
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
    request: &Request,
) -> Result<(), String> {
    open_by(Path::new(OPENER), catalog, machine, report, request)
}

fn open_by(
    opener: &Path,
    catalog: &Catalog,
    machine: &Machine,
    report: &Report,
    request: &Request,
) -> Result<(), String> {
    let id = &request.tool;
    let (name, instances) = report
        .installed(id)
        .ok_or_else(|| format!("`{id}` is not installed"))?;
    let instance = instances
        .get(request.instance)
        .ok_or_else(|| format!("`{id}` has no such installation"))?;
    let target = match opening(name, instance, machine.platform) {
        Some(Opening::App { path }) => path,
        Some(Opening::Terminal) => {
            let session = catalog.tool(id).is_some_and(|tool| tool.terminal);
            write_script(machine, instance, session)?
        }
        None => return Err(format!("Toolup does not open `{id}`")),
    };
    let output = process::command(opener)
        .arg(&target)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{}: {error}", opener.display()))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(match said.trim() {
        "" => format!("{}: {}", opener.display(), output.status),
        said => said.to_string(),
    })
}

/// Writes the script that shows the command of `instance`, and returns where it is. `session`: it
/// runs. macOS opens a `.command` file in the user's terminal: Terminal, or the one the user made the
/// default for such files. Asking Terminal through AppleScript instead would need the user's
/// permission to control it.
fn write_script(machine: &Machine, instance: &Instance, session: bool) -> Result<PathBuf, String> {
    let path = instance.path.as_deref().unwrap_or(Path::new(""));
    let command = path
        .to_str()
        .ok_or_else(|| format!("{}: the path is not UTF-8", path.display()))?;
    let dir = machine.data_dir().join("open");
    // The window's title shows the file's name.
    let name: String = instance
        .bin
        .chars()
        .map(|c| if c == '/' { '-' } else { c })
        .collect();
    let file = dir.join(format!("{name}.command"));
    let failed = |error: std::io::Error| format!("{}: {error}", file.display());
    let text = if session {
        running(command)
    } else {
        // PATH finds the active installation by its name alone.
        let word = if instance.active {
            &instance.bin
        } else {
            command
        };
        // A line break at a prompt may count as the Return.
        if word.chars().any(char::is_control) {
            return Err(format!("{word:?}: the name has a control character"));
        }
        let zsh = dir.join("zsh");
        store::save_private(&zsh.join(".zshenv"), ZSHENV).map_err(failed)?;
        typing(word, &zsh.to_string_lossy())
    };
    store::save_private(&file, &text).map_err(failed)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let owner_runs = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(&file, owner_runs).map_err(failed)?;
    }
    Ok(file)
}

/// `text` as one word of a shell: sh, bash, zsh and fish read it alike.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The script that runs `command`. The terminal starts the user's shell first, so the command has
/// the PATH the user's shell sets.
fn running(command: &str) -> String {
    let command = quoted(command);
    format!("#!/bin/sh\n# Written by Toolup.\ncd ~ || exit\nexec {command}\n")
}

/// The script that opens the user's shell with `word` and a space typed at its first prompt. Each
/// shell takes the text its own way, after the user's own files:
///
/// - zsh through `ZSHENV`, in the directory `zsh`.
/// - bash through a key: the text is what the terminal's answer to "how are you" (`\e[5n`) types.
///   Its files set the prompt, so it starts as the login shell it is in a new window.
/// - fish 4 through `commandline`. fish 3 forgets the text before the prompt.
/// - Any other shell starts under the text.
fn typing(word: &str, zsh: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-+@".contains(c);
    let word = if word.chars().all(plain) {
        word.to_string()
    } else {
        quoted(word)
    };
    let line = quoted(&format!("{word} "));
    let macro_line = quoted(&format!(
        "{} ",
        word.replace('\\', r"\\").replace('"', "\\\"")
    ));
    let zsh = quoted(zsh);
    format!(
        r#"#!/bin/sh
# Written by Toolup.
cd ~ || exit
clear
export TOOLUP_LINE={line}
case "${{SHELL##*/}}" in
zsh)
  if [ -n "${{ZDOTDIR+set}}" ]; then export TOOLUP_ZDOTDIR="$ZDOTDIR"; fi
  export ZDOTDIR={zsh}
  exec "$SHELL"
  ;;
bash)
  TOOLUP_LINE={macro_line}
  export PROMPT_COMMAND='if [ -n "$TOOLUP_LINE" ]; then
    bind "\"\e[0n\": \"$TOOLUP_LINE\""
    printf "\e[5n"
    unset TOOLUP_LINE
    export -n PROMPT_COMMAND
  fi'
  exec "$SHELL" -l
  ;;
fish)
  exec "$SHELL" -C 'commandline -- $TOOLUP_LINE; set -e TOOLUP_LINE'
  ;;
*)
  echo "$TOOLUP_LINE"
  unset TOOLUP_LINE
  exec "${{SHELL:-/bin/zsh}}"
  ;;
esac
"#
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::catalog::{Category, SourceKind};
    use crate::machine::Arch;
    use crate::scan::{Standing, ToolReport};
    use std::os::unix::fs::PermissionsExt;

    fn instance(path: &Path, real_path: &Path) -> Instance {
        Instance {
            source: SourceKind::Unknown,
            manager: None,
            package: None,
            version: None,
            bin: "claude".to_string(),
            path: Some(path.to_path_buf()),
            on_path: true,
            real_path: Some(real_path.to_path_buf()),
            active: true,
            standing: Standing::ReadOnly,
            latest: None,
            outdated: false,
            held: false,
            cask: false,
            rule: None,
            opens: None,
        }
    }

    fn at(path: &str) -> Instance {
        instance(Path::new("/opt/homebrew/bin/tool"), Path::new(path))
    }

    fn app(path: &str) -> Option<Opening> {
        Some(Opening::App { path: path.into() })
    }

    #[test]
    fn a_command_inside_its_own_app_opens_the_app() {
        let codiff = at("/Applications/Codiff.app/Contents/Resources/app/bin/codiff-app");
        let opens = |name, instance: &Instance| opening(name, instance, Platform::Macos);
        assert_eq!(opens("Codiff", &codiff), app("/Applications/Codiff.app"));
        // The outer app comes before a helper inside it.
        let helper = at("/Applications/Codiff.app/Contents/Helper.app/Contents/MacOS/codiff");
        assert_eq!(opens("codiff", &helper), app("/Applications/Codiff.app"));
        // A cask's app may have another name than the package.
        let mut code = at("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code");
        assert_eq!(opens("visual-studio-code", &code), Some(Opening::Terminal));
        code.cask = true;
        assert_eq!(
            opens("visual-studio-code", &code),
            app("/Applications/Visual Studio Code.app")
        );
        // Xcode's git is not Xcode.
        let git = at("/Applications/Xcode.app/Contents/Developer/usr/bin/git");
        assert_eq!(opens("Git", &git), Some(Opening::Terminal));
    }

    #[test]
    fn a_command_outside_an_app_opens_in_a_terminal_on_macos() {
        let uv = at("/opt/homebrew/Cellar/uv/0.12.0/bin/uv");
        let on = |platform| opening("uv", &uv, platform);
        assert_eq!(on(Platform::Macos), Some(Opening::Terminal));
        assert_eq!(on(Platform::Linux), None);
        assert_eq!(on(Platform::Windows), None);
        // A package whose command the scan did not find has nothing to show.
        let mut lost = uv.clone();
        lost.path = None;
        assert_eq!(opening("uv", &lost, Platform::Macos), None);
    }

    #[test]
    fn the_catalog_says_which_commands_run_at_once() {
        let session = |id: &str| Catalog::builtin().tool(id).unwrap().terminal;
        assert!(session("claude-code") && session("gemini-cli"));
        assert!(!session("uv") && !session("ripgrep"));
    }

    fn executable(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn mac(home: &Path) -> Machine {
        Machine {
            platform: Platform::Macos,
            arch: Arch::Arm64,
            home: home.to_path_buf(),
            path: Vec::new(),
            pathext: Vec::new(),
            env: Default::default(),
        }
    }

    /// A Mac in a temporary directory, whose opener writes down what it was given.
    #[test]
    fn opening_hands_macos_a_script_that_runs_that_installation_at_home() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        let home = base.join("home");
        std::fs::create_dir_all(&home).unwrap();
        // A path a shell would take apart.
        let claude = base.join("it's $HOME; a dir/claude");
        executable(
            &claude,
            "#!/bin/sh\necho \"ran in $(pwd) with $# arguments\"\n",
        );
        let opener = base.join("open");
        let given = base.join("given");
        executable(
            &opener,
            &format!("#!/bin/sh\nprintf %s \"$1\" > '{}'\n", given.display()),
        );
        let machine = mac(&home);
        let mut report: Report = serde_json::from_value(serde_json::json!({
            "platform": "macos", "home": home, "elapsed_ms": 0, "tools": [], "others": [],
            "strays": [], "findings": []
        }))
        .unwrap();
        report.tools.push(ToolReport {
            id: "claude-code".to_string(),
            name: "Claude Code".to_string(),
            category: Category::Ai,
            recipe_source: None,
            instances: vec![instance(&claude, &claude)],
        });
        let ask = |opener: &Path, tool: &str, instance: usize| {
            let request = Request {
                tool: tool.to_string(),
                instance,
            };
            open_by(opener, Catalog::builtin(), &machine, &report, &request)
        };

        ask(&opener, "claude-code", 0).unwrap();
        let script = PathBuf::from(std::fs::read_to_string(&given).unwrap());
        assert_eq!(script, home.join(".local/share/toolup/open/claude.command"));
        let mode = std::fs::metadata(&script).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        let ran = std::process::Command::new(&script)
            .env("HOME", &home)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            format!("ran in {} with 0 arguments\n", home.display())
        );

        assert!(ask(&opener, "claude-code", 1).is_err());
        assert!(ask(&opener, "ripgrep", 0).is_err());
        // What the opener says reaches the user.
        let refusing = base.join("refusing");
        executable(&refusing, "#!/bin/sh\necho 'no application' >&2\nexit 1\n");
        assert_eq!(
            ask(&refusing, "claude-code", 0),
            Err("no application".to_string())
        );
    }
    #[test]
    fn a_shell_reads_the_command_at_the_prompt_as_one_word() {
        assert!(typing("uv", "/z").contains("TOOLUP_LINE='uv '\n"));
        let line = |word: &str| {
            let script = typing(word, "/z");
            let lines = script.lines().map(str::trim);
            let mut values = lines.filter_map(|line| line.split_once("TOOLUP_LINE='"));
            (
                values.next().unwrap().1.to_string(),
                values.next().unwrap().1.to_string(),
            )
        };
        let plain = "/opt/homebrew/bin/python3.13 '".to_string();
        assert_eq!(line("/opt/homebrew/bin/python3.13"), (plain.clone(), plain));
        // In quotes for the prompt, and the whole of it in quotes again for the script. bash's key
        // also takes `\` and `"` apart.
        let taken_apart = r#"a b"\c"#;
        assert_eq!(
            line(taken_apart),
            (
                r#"'\''a b"\c'\'' '"#.to_string(),
                r#"'\''a b\"\\c'\'' '"#.to_string()
            )
        );

        let home = tempfile::tempdir().unwrap();
        let mut uv = instance(Path::new("/bin/uv\r"), Path::new("/bin/uv"));
        uv.active = false;
        assert!(write_script(&mac(home.path()), &uv, false).is_err());
    }

    /// The window of a terminal: a script on a pseudo terminal, and what it shows.
    struct Window {
        child: std::process::Child,
        terminal: std::fs::File,
        shown: std::sync::mpsc::Receiver<Vec<u8>>,
        text: String,
    }

    impl Window {
        fn open(script: &Path, shell: &Path, home: &Path, path: &str) -> Window {
            use std::io::{Read, Write};
            use std::os::fd::FromRawFd;
            use std::os::unix::process::CommandExt;
            let (mut ours, mut theirs) = (0, 0);
            // SAFETY: openpty fills the two descriptors, and takes null for the rest.
            let opened = unsafe {
                libc::openpty(
                    &mut ours,
                    &mut theirs,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            assert_eq!(opened, 0, "{}", std::io::Error::last_os_error());
            // SAFETY: the two are open and belong to nobody else.
            let (terminal, theirs) = unsafe {
                (
                    std::fs::File::from_raw_fd(ours),
                    std::fs::File::from_raw_fd(theirs),
                )
            };
            let mut command = std::process::Command::new(script);
            command
                .env_clear()
                .env("HOME", home)
                .env("PATH", path)
                .env("SHELL", shell)
                .env("TERM", "xterm-256color")
                // macOS's zsh and bash read a file of their own for Terminal.
                .env("TERM_PROGRAM", "Apple_Terminal")
                .stdin(theirs.try_clone().unwrap())
                .stdout(theirs.try_clone().unwrap())
                .stderr(theirs);
            // SAFETY: both calls are safe between fork and exec.
            unsafe {
                command.pre_exec(|| {
                    let own = libc::setsid() != -1 && libc::ioctl(0, libc::TIOCSCTTY as _, 0) != -1;
                    own.then_some(()).ok_or_else(std::io::Error::last_os_error)
                });
            }
            let child = command.spawn().unwrap();
            drop(command);
            let (send, shown) = std::sync::mpsc::channel();
            let (mut reads, mut answers) =
                (terminal.try_clone().unwrap(), terminal.try_clone().unwrap());
            std::thread::spawn(move || {
                let mut bytes = [0; 4096];
                while let Ok(count @ 1..) = reads.read(&mut bytes) {
                    let bytes = &bytes[..count];
                    let asked = |question: &[u8]| {
                        bytes.windows(question.len()).any(|part| part == question)
                    };
                    // What a terminal answers: it is well, and it is a VT220.
                    if asked(b"\x1b[5n") {
                        let _ = answers.write_all(b"\x1b[0n");
                    }
                    if asked(b"\x1b[c") || asked(b"\x1b[0c") {
                        let _ = answers.write_all(b"\x1b[?62;c");
                    }
                    if send.send(bytes.to_vec()).is_err() {
                        break;
                    }
                }
            });
            Window {
                child,
                terminal,
                shown,
                text: String::new(),
            }
        }

        fn types(&mut self, keys: &str) {
            std::io::Write::write_all(&mut self.terminal, keys.as_bytes()).unwrap();
        }

        /// Waits until the window shows `text`, spaces and what is no text aside: a shell moves
        /// the cursor over a space as often as it writes one.
        fn waits_for(&mut self, text: &str) {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !self.text.contains(text) {
                let left = end.saturating_duration_since(std::time::Instant::now());
                let Ok(bytes) = self.shown.recv_timeout(left) else {
                    panic!("no {text:?} in {:?}", self.text);
                };
                let mut chars = String::from_utf8_lossy(&bytes).into_owned();
                while let Some(start) = chars.find('\x1b') {
                    let rest = &chars[start + 1..];
                    let end = match rest.chars().next() {
                        Some('[') => rest[1..].find(|c: char| ('@'..='~').contains(&c)),
                        Some(']') => rest[1..].find(['\x07', '\\']),
                        _ => Some(0),
                    };
                    let end = end.map_or(chars.len(), |end| (start + end + 3).min(chars.len()));
                    chars.replace_range(start..end, "");
                }
                chars.retain(|c| !c.is_whitespace() && !c.is_control());
                self.text.push_str(&chars);
            }
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// The shells of this machine, each with a file of the user's that sets the prompt and one that
    /// is read before it. macOS has zsh and bash.
    #[test]
    fn a_shell_starts_with_the_command_at_its_prompt_and_does_not_run_it() {
        let shells = [
            ("zsh", ["/bin/zsh", "/usr/bin/zsh"].as_slice()),
            ("bash", &["/bin/bash"]),
            ("fish", &["/opt/homebrew/bin/fish", "/usr/local/bin/fish"]),
        ];
        for (shell, places) in shells {
            let Some(program) = places.iter().map(Path::new).find(|path| path.exists()) else {
                assert!(!cfg!(target_os = "macos") || shell == "fish", "no {shell}");
                continue;
            };
            let root = tempfile::tempdir().unwrap();
            let home = root.path().canonicalize().unwrap();
            let bin = home.join("bin");
            let ran = home.join("ran");
            let uv = bin.join("uv");
            let tool = format!(
                "#!/bin/sh\necho \"$0 $*\" >> '{}'\necho \"done: $*\"\n",
                ran.display()
            );
            executable(&uv, &tool);
            let other = home.join("a dir/uv");
            executable(&other, &tool);
            let config = home.join(".config");
            std::fs::create_dir_all(config.join("fish")).unwrap();
            let files = [
                (".zshenv", "export ZDOTDIR=~/.config\n"),
                (".config/.zshrc", "PS1='ready> '\n"),
                (".bash_profile", "PS1='ready> '\n"),
                (
                    ".config/fish/config.fish",
                    "function fish_prompt\n  echo -n 'ready> '\nend\n",
                ),
            ];
            for (name, text) in files {
                std::fs::write(home.join(name), text).unwrap();
            }
            let path = format!("{}:/usr/bin:/bin", bin.display());

            let mut there = instance(&uv, &uv);
            there.bin = "uv".to_string();
            let script = write_script(&mac(&home), &there, false).unwrap();
            let mut window = Window::open(&script, program, &home, &path);
            window.waits_for("ready>uv");
            // fish asks a command for its completions, on its own.
            if shell != "fish" {
                assert!(!ran.exists(), "{shell} ran the command");
            }
            window.types("tool list\r");
            window.waits_for("done:toollist");
            window.types("echo \"left:$TOOLUP_LINE$TOOLUP_ZDOTDIR.\"\r");
            window.waits_for("left:.");
            drop(window);

            // An installation PATH does not lead to is there by its path.
            let mut hidden = instance(&other, &other);
            hidden.bin = "uv".to_string();
            hidden.active = false;
            let script = write_script(&mac(&home), &hidden, false).unwrap();
            let mut window = Window::open(&script, program, &home, &path);
            window.waits_for("ready>'");
            window.types("sync\r");
            window.waits_for("done:sync");
            let ran = std::fs::read_to_string(&ran).unwrap();
            assert!(
                ran.contains(&format!("{} sync\n", other.display())),
                "{ran}"
            );
        }
    }
}
