//! What was installed or put back, kept on this PC. Neither serial numbers nor device identifiers
//! are written there.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::policy::{is_token, Scan};
use crate::transaction::{Report, Request, Status, Task};

const CAPACITY: usize = 60;
const LARGEST_FILE: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Install,
    Return,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Seconds since 1970.
    pub at: u64,
    pub kind: Kind,
    pub name: String,
    pub from: String,
    pub to: String,
    /// `None` for a driver that was not started because an earlier one stopped the selection.
    pub outcome: Option<Status>,
    /// Names the folder that holds the drivers from before.
    pub backup: Option<String>,
    pub restart: bool,
}

pub fn records(request: &Request, scan: &Scan, report: Report, at: u64) -> Vec<Record> {
    let backup = report.backup.then(|| request.folder.clone());
    match &request.task {
        Task::Return(key) => scan
            .devices
            .iter()
            .find(|device| device.fingerprint() == *key)
            .map(|device| Record {
                at,
                kind: Kind::Return,
                name: device.name.clone(),
                from: device.version.clone(),
                to: String::new(),
                outcome: Some(report.status),
                backup,
                restart: report.restart,
            })
            .into_iter()
            .collect(),
        Task::Install(keys) => keys
            .iter()
            .enumerate()
            .filter_map(|(position, key)| {
                let offer = scan.offers.iter().find(|offer| offer.key == *key)?;
                let device = &scan.devices[offer.device?];
                let done = position < report.done;
                let outcome = if done {
                    Some(Status::Done)
                } else if report.status != Status::Restart
                    && position == report.culprit.unwrap_or(report.done)
                {
                    Some(report.status)
                } else {
                    None
                };
                Some(Record {
                    at,
                    kind: Kind::Install,
                    name: device.name.clone(),
                    from: device.version.clone(),
                    to: offer.offer.version().unwrap_or_default().to_owned(),
                    outcome,
                    backup: backup.clone(),
                    restart: report.restart && position + 1 == report.done,
                })
            })
            .collect(),
    }
}

pub struct Journal {
    file: PathBuf,
    records: Vec<Record>,
}

impl Journal {
    pub fn load(folder: &Path) -> Self {
        let file = folder.join("history.json");
        let records = read(&file).unwrap_or_else(|error| {
            // Kept beside it, so a damaged history is never silently overwritten.
            if error.kind() != io::ErrorKind::NotFound {
                let _ = fs::rename(&file, folder.join("history.damaged.json"));
            }
            Vec::new()
        });
        Self { file, records }
    }

    /// The latest first.
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn holds_backup(&self, folder: &str) -> bool {
        self.records
            .iter()
            .any(|record| record.backup.as_deref() == Some(folder))
    }

    pub fn add(&mut self, records: Vec<Record>) -> io::Result<()> {
        self.records.splice(0..0, records);
        self.records.truncate(CAPACITY);
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = self.file.with_extension("json.new");
        fs::write(&new, serde_json::to_vec_pretty(&self.records)?)?;
        fs::rename(new, &self.file)
    }
}

fn read(file: &Path) -> io::Result<Vec<Record>> {
    let mut data = Vec::new();
    File::open(file)?
        .take(LARGEST_FILE + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 > LARGEST_FILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let records: Vec<Record> = serde_json::from_slice(&data)?;
    let sound = |record: &Record| {
        record.backup.as_ref().is_none_or(|name| is_token(name, 32))
            && [&record.name, &record.from, &record.to]
                .iter()
                .all(|text| text.len() <= 768 && !text.chars().any(char::is_control))
    };
    if records.len() > CAPACITY || !records.iter().all(sound) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::tests::example;

    fn request(scan: &Scan) -> Request {
        Request {
            folder: "ab".repeat(16),
            task: Task::Install(scan.offers.iter().map(|offer| offer.key.clone()).collect()),
        }
    }

    #[test]
    fn a_failure_is_written_against_the_right_driver() {
        let scan = example(3);
        let request = request(&scan);
        let outcomes = |report| -> Vec<Option<Status>> {
            records(&request, &scan, report, 1)
                .iter()
                .map(|record| record.outcome)
                .collect()
        };
        let report = |status, done, culprit| Report {
            status,
            done,
            culprit,
            restart: status == Status::Restart,
            backup: true,
        };
        assert_eq!(
            outcomes(report(Status::Download, 0, Some(1))),
            [None, Some(Status::Download), None]
        );
        assert_eq!(
            outcomes(report(Status::Installation, 1, None)),
            [Some(Status::Done), Some(Status::Installation), None]
        );
        assert_eq!(
            outcomes(report(Status::Restart, 1, None)),
            [Some(Status::Done), None, None]
        );
        let rows = records(&request, &scan, report(Status::Restart, 1, None), 1);
        assert_eq!((rows[0].restart, rows[1].restart), (true, false));
        assert_eq!(
            (rows[0].from.as_str(), rows[0].to.as_str()),
            ("1.2.3.4", "2.0.0.0")
        );

        let back = Request {
            folder: request.folder.clone(),
            task: Task::Return(scan.devices[2].fingerprint()),
        };
        let rows = records(&back, &scan, report(Status::NoPrevious, 0, None), 1);
        assert_eq!(rows[0].name, "Network 2");
        assert_eq!(rows[0].outcome, Some(Status::NoPrevious));
    }

    #[test]
    fn the_history_survives_a_restart_and_a_damaged_file() {
        let folder = tempfile::tempdir().unwrap();
        let scan = example(2);
        let report = Report {
            done: 2,
            backup: true,
            ..Default::default()
        };
        let rows = records(&request(&scan), &scan, report, 7);
        let mut journal = Journal::load(folder.path());
        for _ in 0..40 {
            journal.add(rows.clone()).unwrap();
        }
        let journal = Journal::load(folder.path());
        assert_eq!(journal.records().len(), CAPACITY);
        assert_eq!(journal.records()[..2], rows[..]);
        assert!(journal.holds_backup(&"ab".repeat(16)) && !journal.holds_backup("C:"));

        let file = folder.path().join("history.json");
        let changed =
            fs::read_to_string(&file)
                .unwrap()
                .replacen(&"ab".repeat(16), r"..\\..\\Windows", 1);
        fs::write(&file, changed).unwrap();
        assert!(Journal::load(folder.path()).records().is_empty());
        assert!(folder.path().join("history.damaged.json").exists());
    }
}
