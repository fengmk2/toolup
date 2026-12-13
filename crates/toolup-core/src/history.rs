//! The tasks that ended, kept in Toolup's data directory: what each one ran, what it printed
//! and how it ended. One file per task, and the newest [`KEPT`] stay.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::machine::Machine;
use crate::store;
use crate::tasks::{Plan, Status};

/// How many tasks the history keeps.
pub const KEPT: usize = 200;

/// A task that ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub plan: Plan,
    /// The plan's steps as text.
    pub steps: Vec<String>,
    pub status: Status,
    /// Why it failed.
    pub message: Option<String>,
    /// The commands it ran and every line they printed.
    pub output: Vec<String>,
    /// When the task was added, in seconds since 1970.
    pub added: u64,
    /// When it ended.
    pub ended: u64,
}

/// The history in one directory.
#[derive(Debug, Clone)]
pub struct History {
    dir: PathBuf,
}

impl History {
    /// The history of the user of `machine`.
    pub fn of(machine: &Machine) -> History {
        History {
            dir: machine.data_dir().join("history"),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Writes `record` as a new file and returns where. Deletes the oldest files once there are
    /// more than [`KEPT`].
    pub fn add(&self, record: &Record) -> std::io::Result<PathBuf> {
        let text = serde_json::to_string(record)?;
        // The names sort in the order of writing: by the millisecond, then by this program's
        // count of writes. Two programs may write in the same millisecond, so each adds its id.
        let name = format!(
            "{:013}-{:010}-{}.json",
            now().as_millis(),
            store::next(),
            std::process::id()
        );
        let file = self.dir.join(name);
        store::save(&file, &text)?;
        let files = self.files();
        for old in &files[..files.len().saturating_sub(KEPT)] {
            let _ = std::fs::remove_file(old);
        }
        Ok(file)
    }

    /// The tasks that ended, oldest first, each with its file. A file that does not read as a
    /// record is left out.
    pub fn list(&self) -> Vec<(PathBuf, Record)> {
        let read = |file: PathBuf| {
            let record = serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()?;
            Some((file, record))
        };
        self.files().into_iter().filter_map(read).collect()
    }

    /// The record files, oldest first.
    fn files(&self) -> Vec<PathBuf> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let is_record = |path: &PathBuf| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.ends_with(".json") && !name.starts_with('.')
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(is_record)
            .collect();
        files.sort();
        files
    }
}

fn now() -> std::time::Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// The time now, in seconds since 1970.
pub(crate) fn seconds() -> u64 {
    now().as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::SourceKind;
    use crate::tasks::Action;

    fn record(tool: &str) -> Record {
        Record {
            plan: Plan {
                tool: tool.to_string(),
                name: tool.to_string(),
                action: Action::Install,
                source: SourceKind::Homebrew,
                steps: Vec::new(),
                also_deletes: Vec::new(),
                replaces: None,
                target: None,
                path: None,
                proxy: None,
                recipe: None,
            },
            steps: Vec::new(),
            status: Status::Succeeded,
            message: None,
            output: vec![format!("$ brew install {tool}")],
            added: 1_796_900_000,
            ended: 1_796_900_004,
        }
    }

    #[test]
    fn keeps_the_newest_records_in_the_order_they_were_written() {
        let root = tempfile::tempdir().unwrap();
        let history = History {
            dir: root.path().join("toolup/history"),
        };
        assert_eq!(history.list(), []);

        let extra = 3;
        for number in 0..KEPT + extra {
            let file = history.add(&record(&format!("tool-{number}"))).unwrap();
            assert!(file.starts_with(history.dir()), "{file:?}");
        }
        // Something else in the directory, and a record cut short.
        std::fs::write(history.dir().join("notes.txt"), "mine").unwrap();
        std::fs::write(history.dir().join("9999999999999-1-1.json"), "{\"plan\":").unwrap();

        let kept = history.list();
        assert_eq!(kept.len(), KEPT);
        let tools: Vec<&str> = kept
            .iter()
            .map(|(_, kept)| kept.plan.tool.as_str())
            .collect();
        assert_eq!(tools[0], format!("tool-{extra}"));
        assert_eq!(tools[KEPT - 1], format!("tool-{}", KEPT + extra - 1));
        let (file, last) = &kept[KEPT - 1];
        assert_eq!(last, &record(&format!("tool-{}", KEPT + extra - 1)));
        assert!(file.is_file());
        assert!(history.dir().join("notes.txt").is_file());
    }
}
