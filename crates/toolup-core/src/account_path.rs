//! PATH on Windows, where no shell reads a configuration file for it: the `Path` value of
//! `HKEY_CURRENT_USER\Environment`, which Windows adds to the PATH of every program the user
//! starts. Toolup puts its bin directory first in that value, as the line it writes for a Unix
//! shell does, and tells the programs that are running that the environment changed: a terminal
//! opened after that has the directory. Taking it out again removes only that one entry.

use std::path::Path;

use crate::machine::Machine;

/// Where the value is, as the settings page names it.
pub const SHOWN: &str = r"HKEY_CURRENT_USER\Environment";

/// An entry the way two spellings of one directory compare: `%NAME%` expanded, `/` as `\`, no
/// `\` at the end, and no case.
fn same(entry: &str, machine: &Machine) -> String {
    let expanded = machine.expand(entry.trim()).display().to_string();
    let expanded = expanded.replace('/', "\\");
    expanded.trim_end_matches('\\').to_lowercase()
}

/// Whether the value has `dir`, in any spelling.
pub fn has(value: &str, dir: &Path, machine: &Machine) -> bool {
    let dir = same(&dir.display().to_string(), machine);
    value.split(';').any(|entry| same(entry, machine) == dir)
}

/// The value with `dir` as its first entry.
pub fn with(value: &str, dir: &Path) -> String {
    let rest = value.trim_start_matches(';');
    match rest.is_empty() {
        true => dir.display().to_string(),
        false => format!("{};{rest}", dir.display()),
    }
}

/// The value without the entry `dir`, spelled as Toolup wrote it. `None` when the value has no
/// such entry: another spelling is the user's own.
pub fn without(value: &str, dir: &Path) -> Option<String> {
    let dir = dir.display().to_string();
    let entries: Vec<&str> = value.split(';').collect();
    let at = entries.iter().position(|entry| *entry == dir)?;
    let rest: Vec<&str> = entries
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != at)
        .map(|(_, entry)| *entry)
        .collect();
    Some(rest.join(";"))
}

/// The value as it is now. Empty when the account has none.
pub fn value() -> Result<String, String> {
    registry::read(KEY).map(|(value, _)| value)
}

/// Puts `dir` first in the value. `false` when the value has it in some spelling already.
pub fn add(dir: &Path, machine: &Machine) -> Result<bool, String> {
    let changed = registry::add(KEY, dir, machine)?;
    if changed {
        registry::announce();
    }
    Ok(changed)
}

/// Takes out the entry `dir` that [`add`] wrote. `false` when the value has no such entry.
pub fn remove(dir: &Path) -> Result<bool, String> {
    let changed = registry::remove(KEY, dir)?;
    if changed {
        registry::announce();
    }
    Ok(changed)
}

/// The key under `HKEY_CURRENT_USER` that holds the value.
const KEY: &str = "Environment";

#[cfg(windows)]
mod registry {
    use std::path::Path;

    use windows_registry::{CURRENT_USER, Type};

    use super::{SHOWN, has, with, without};
    use crate::machine::Machine;

    const NAME: &str = "Path";

    fn failed(error: impl std::fmt::Display) -> String {
        format!("{SHOWN}: {error}")
    }

    /// The value, and whether it is of the kind that expands `%NAME%`. A value that is not there
    /// reads as an empty one of that kind, which is what Windows itself writes.
    pub fn read(key: &str) -> Result<(String, bool), String> {
        let key = CURRENT_USER.create(key).map_err(failed)?;
        let expands = match key.get_type(NAME) {
            Ok(Type::String) => false,
            Ok(Type::ExpandString) => true,
            Ok(_) => return Err(format!("{SHOWN}: {NAME} is not a text")),
            Err(_) => return Ok((String::new(), true)),
        };
        let value = key.get_hstring(NAME).map_err(failed)?;
        Ok((value.to_string_lossy(), expands))
    }

    fn write(key: &str, value: &str, expands: bool) -> Result<(), String> {
        let key = CURRENT_USER.create(key).map_err(failed)?;
        let written = match expands {
            true => key.set_expand_string(NAME, value),
            false => key.set_string(NAME, value),
        };
        written.map_err(failed)
    }

    pub fn add(key: &str, dir: &Path, machine: &Machine) -> Result<bool, String> {
        let (value, expands) = read(key)?;
        if has(&value, dir, machine) {
            return Ok(false);
        }
        write(key, &with(&value, dir), expands)?;
        Ok(true)
    }

    pub fn remove(key: &str, dir: &Path) -> Result<bool, String> {
        let (value, expands) = read(key)?;
        let Some(rest) = without(&value, dir) else {
            return Ok(false);
        };
        write(key, &rest, expands)?;
        Ok(true)
    }

    windows_link::link!("user32.dll" "system" fn SendMessageTimeoutW(
        window: *mut core::ffi::c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize);

    /// Tells the programs that are running that the environment changed. Explorer reads it again,
    /// so a terminal started from it has the new PATH. A program that does not answer within a
    /// second is left to itself.
    pub fn announce() {
        const BROADCAST: *mut core::ffi::c_void = 0xffff as *mut core::ffi::c_void;
        const SETTING_CHANGE: u32 = 0x001A;
        const ABORT_IF_HUNG: u32 = 0x0002;
        let what: Vec<u16> = "Environment".encode_utf16().chain([0]).collect();
        let mut result = 0usize;
        // SAFETY: `what` is a text that ends with 0 and lives through the call, and `result` is a
        // place for the answer.
        unsafe {
            SendMessageTimeoutW(
                BROADCAST,
                SETTING_CHANGE,
                0,
                what.as_ptr() as isize,
                ABORT_IF_HUNG,
                1000,
                &mut result,
            );
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::catalog::Platform;

        /// A key of its own under `HKEY_CURRENT_USER`, deleted at the end.
        struct Scratch(String);

        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = CURRENT_USER.remove_tree(&self.0);
            }
        }

        #[test]
        fn adds_and_takes_out_the_directory_and_keeps_the_kind_of_value() {
            let scratch = Scratch(format!(r"Software\Toolup tests\{}", std::process::id()));
            let key = scratch.0.as_str();
            let machine = Machine::current();
            assert_eq!(machine.platform, Platform::Windows);
            let dir = Path::new(r"C:\Users\me\AppData\Local\toolup\bin");

            // No value yet: one of the kind that expands, with the directory alone.
            assert!(add(key, dir, &machine).unwrap());
            assert_eq!(read(key).unwrap(), (dir.display().to_string(), true));
            assert!(remove(key, dir).unwrap());
            assert_eq!(read(key).unwrap(), (String::new(), true));

            // A plain value stays plain, and the user's entries stay as they were.
            let mine = r"C:\Tools;%USERPROFILE%\go\bin";
            CURRENT_USER
                .create(key)
                .unwrap()
                .set_string(NAME, mine)
                .unwrap();
            assert!(add(key, dir, &machine).unwrap());
            let added = format!(r"{};{mine}", dir.display());
            assert_eq!(read(key).unwrap(), (added, false));
            assert!(!add(key, dir, &machine).unwrap());
            assert!(remove(key, dir).unwrap());
            assert_eq!(read(key).unwrap(), (mine.to_string(), false));
            assert!(!remove(key, dir).unwrap());
        }
    }
}

#[cfg(not(windows))]
mod registry {
    use std::path::Path;

    use crate::machine::Machine;

    const ONLY: &str = "the PATH of the account is a setting of Windows";

    pub fn read(_key: &str) -> Result<(String, bool), String> {
        Err(ONLY.to_string())
    }

    pub fn add(_key: &str, _dir: &Path, _machine: &Machine) -> Result<bool, String> {
        Err(ONLY.to_string())
    }

    pub fn remove(_key: &str, _dir: &Path) -> Result<bool, String> {
        Err(ONLY.to_string())
    }

    pub fn announce() {}
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::catalog::Platform;
    use crate::machine::Arch;

    fn windows() -> Machine {
        let env = [
            ("USERPROFILE", r"C:\Users\me"),
            ("LOCALAPPDATA", r"C:\Users\me\AppData\Local"),
        ];
        Machine {
            platform: Platform::Windows,
            arch: Arch::X64,
            home: PathBuf::from(r"C:\Users\me"),
            path: Vec::new(),
            pathext: Vec::new(),
            env: env
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        }
    }

    const DIR: &str = r"C:\Users\me\AppData\Local\toolup\bin";

    #[test]
    fn finds_the_directory_in_any_spelling() {
        let machine = windows();
        let dir = Path::new(DIR);
        for value in [
            DIR,
            r"C:\Tools;c:\users\ME\appdata\local\Toolup\BIN\",
            r"%LOCALAPPDATA%\toolup\bin;C:\Tools",
            r"%localappdata%/toolup/bin",
            r" C:\Users\me\AppData\Local\toolup\bin ",
        ] {
            assert!(has(value, dir, &machine), "{value}");
        }
        for value in ["", r"C:\Tools", r"C:\Users\me\AppData\Local\toolup\bin2"] {
            assert!(!has(value, dir, &machine), "{value}");
        }
    }

    #[test]
    fn puts_the_directory_first_and_takes_out_only_its_own_entry() {
        let dir = Path::new(DIR);
        assert_eq!(with("", dir), DIR);
        assert_eq!(with(";", dir), DIR);
        assert_eq!(
            with(r"C:\Tools;D:\bin", dir),
            format!(r"{DIR};C:\Tools;D:\bin")
        );

        let added = format!(r"{DIR};C:\Tools;D:\bin");
        assert_eq!(without(&added, dir).as_deref(), Some(r"C:\Tools;D:\bin"));
        assert_eq!(without(DIR, dir).as_deref(), Some(""));
        let between = format!(r"C:\Tools;{DIR};D:\bin");
        assert_eq!(without(&between, dir).as_deref(), Some(r"C:\Tools;D:\bin"));
        // The user's own spelling stays.
        assert_eq!(without(r"%LOCALAPPDATA%\toolup\bin;C:\Tools", dir), None);
        assert_eq!(without(r"C:\Tools", dir), None);
    }
}
