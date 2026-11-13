//! Everything the user has done, plus loading and saving it.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::roadmap::Roadmap;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OffKind {
    /// Exam week: revision only, the plan does not advance.
    Exam,
    /// Extra week spent on the same plan week.
    Catchup,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Ship {
    pub url: String,
    pub date: Option<NaiveDate>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Outreach {
    pub id: u32,
    pub name: String,
    pub channel: String,
    pub note: String,
    /// 0 sent, 1 replied, 2 call booked, 3 won, 4 no / closed.
    pub status: u8,
    pub date: Option<NaiveDate>,
}

pub const OUTREACH_STATUSES: [&str; 5] = ["Sent", "Replied", "Call", "Won", "Closed"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TimeEntry {
    pub date: NaiveDate,
    pub minutes: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub reminders: bool,
    pub hour: u32,
    pub minute: u32,
    pub github_user: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { reminders: false, hour: 19, minute: 0, github_user: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct State {
    pub version: u32,
    pub roadmap_id: String,
    /// Monday of plan week 1.
    pub start: Option<NaiveDate>,
    /// Calendar weeks (counted from `start`) that do not advance the plan.
    pub off_weeks: BTreeMap<i64, OffKind>,
    /// Exam mode is on since this calendar week.
    pub exam_since: Option<i64>,
    /// Week numbers pushed to the end of the plan.
    pub deferred: Vec<u32>,
    pub topics: BTreeMap<String, NaiveDate>,
    pub builds: BTreeMap<u32, NaiveDate>,
    pub ships: BTreeMap<u32, Ship>,
    pub notes: BTreeMap<u32, String>,
    /// Project id -> one flag per stage.
    pub stages: BTreeMap<String, Vec<bool>>,
    pub outreach: Vec<Outreach>,
    pub next_outreach_id: u32,
    pub time: Vec<TimeEntry>,
    /// Unix seconds at which the focus timer was started.
    pub timer_started: Option<i64>,
    pub checks: BTreeSet<String>,
    pub explain: BTreeMap<String, u8>,
    pub profiles: BTreeSet<usize>,
    pub client_won: bool,
    pub settings: Settings,
}

impl State {
    pub fn fresh(roadmap: &Roadmap) -> State {
        State { version: 1, roadmap_id: roadmap.id.clone(), next_outreach_id: 1, ..State::default() }
    }

    pub fn minutes_on(&self, date: NaiveDate) -> u32 {
        self.time.iter().filter(|t| t.date == date).map(|t| t.minutes).sum()
    }

    pub fn minutes_between(&self, from: NaiveDate, to: NaiveDate) -> u32 {
        self.time.iter().filter(|t| t.date >= from && t.date <= to).map(|t| t.minutes).sum()
    }

    pub fn total_minutes(&self) -> u32 {
        self.time.iter().map(|t| t.minutes).sum()
    }

    pub fn add_minutes(&mut self, date: NaiveDate, minutes: u32) {
        if minutes > 0 {
            self.time.push(TimeEntry { date, minutes });
        }
    }

    /// Removes the most recent entry logged for `date`. Returns its minutes.
    pub fn undo_last_minutes(&mut self, date: NaiveDate) -> Option<u32> {
        let pos = self.time.iter().rposition(|t| t.date == date)?;
        Some(self.time.remove(pos).minutes)
    }

    pub fn stage_done(&self, project: &str, stage: usize) -> bool {
        self.stages.get(project).and_then(|v| v.get(stage)).copied().unwrap_or(false)
    }

    pub fn toggle_stage(&mut self, project: &str, stage: usize, stage_count: usize) -> bool {
        let v = self.stages.entry(project.to_string()).or_default();
        if v.len() < stage_count {
            v.resize(stage_count, false);
        }
        if stage < v.len() {
            v[stage] = !v[stage];
            v[stage]
        } else {
            false
        }
    }

    pub fn outreach_sent(&self) -> usize {
        self.outreach.len()
    }

    pub fn outreach_with_status(&self, status: u8) -> usize {
        self.outreach.iter().filter(|o| o.status == status).count()
    }

    pub fn has_client(&self) -> bool {
        self.client_won || self.outreach.iter().any(|o| o.status == 3)
    }
}

/// On-disk storage in the app's private files directory.
pub struct Storage {
    dir: PathBuf,
}

impl Storage {
    pub fn new(dir: impl Into<PathBuf>) -> Storage {
        let dir = dir.into();
        let _ = std::fs::create_dir_all(&dir);
        Storage { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn state_path(&self) -> PathBuf {
        self.dir.join("state.json")
    }

    fn roadmap_path(&self) -> PathBuf {
        self.dir.join("roadmap.json")
    }

    fn archive_path(&self, roadmap_id: &str) -> PathBuf {
        let safe: String = roadmap_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        self.dir.join(format!("state-{safe}.json"))
    }

    /// The custom roadmap if one was loaded, otherwise the bundled one.
    pub fn load_roadmap(&self) -> Roadmap {
        std::fs::read_to_string(self.roadmap_path())
            .ok()
            .and_then(|s| Roadmap::parse(&s).ok())
            .unwrap_or_else(Roadmap::default_roadmap)
    }

    pub fn load_state(&self, roadmap: &Roadmap) -> State {
        let loaded = std::fs::read_to_string(self.state_path()).ok().and_then(|s| serde_json::from_str::<State>(&s).ok());
        match loaded {
            Some(st) if st.roadmap_id == roadmap.id => st,
            _ => State::fresh(roadmap),
        }
    }

    pub fn save_state(&self, state: &State) -> std::io::Result<()> {
        write_atomic(&self.state_path(), &serde_json::to_string(state).unwrap_or_default())
    }

    /// Switches to another roadmap. Progress on the current one is kept and
    /// restored if that roadmap is loaded again later.
    pub fn switch_roadmap(&self, current: &State, new_json: &str) -> Result<(Roadmap, State), String> {
        let rm = Roadmap::parse(new_json)?;
        if !current.roadmap_id.is_empty() {
            write_atomic(&self.archive_path(&current.roadmap_id), &serde_json::to_string(current).unwrap_or_default())
                .map_err(|e| e.to_string())?;
        }
        write_atomic(&self.roadmap_path(), new_json).map_err(|e| e.to_string())?;
        let state = std::fs::read_to_string(self.archive_path(&rm.id))
            .ok()
            .and_then(|s| serde_json::from_str::<State>(&s).ok())
            .filter(|s| s.roadmap_id == rm.id)
            .unwrap_or_else(|| State::fresh(&rm));
        self.save_state(&state).map_err(|e| e.to_string())?;
        Ok((rm, state))
    }

    pub fn write_file(&self, name: &str, contents: &str) -> std::io::Result<PathBuf> {
        let path = self.dir.join(name);
        write_atomic(&path, contents)?;
        Ok(path)
    }

    /// Reads and removes a file dropped by the platform layer (file picker results).
    pub fn take_file(&self, name: &str) -> Option<String> {
        let path = self.dir.join(name);
        let text = std::fs::read_to_string(&path).ok()?;
        let _ = std::fs::remove_file(&path);
        Some(text)
    }
}

fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

/// A full backup: the roadmap and the progress made on it.
#[derive(Serialize, Deserialize)]
pub struct Backup {
    pub app: String,
    pub roadmap: Roadmap,
    pub state: State,
}

pub const BACKUP_TAG: &str = "roadmap-tracker-backup-v1";

pub fn make_backup(roadmap: &Roadmap, state: &State) -> String {
    serde_json::to_string_pretty(&Backup { app: BACKUP_TAG.into(), roadmap: roadmap.clone(), state: state.clone() })
        .unwrap_or_default()
}

pub enum Imported {
    Backup(Box<Backup>),
    Roadmap(String),
}

/// Works out whether a picked file is a backup or a bare roadmap definition.
pub fn parse_import(text: &str) -> Result<Imported, String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| "That file is not valid JSON".to_string())?;
    if value.get("app").and_then(|v| v.as_str()) == Some(BACKUP_TAG) {
        let backup: Backup = serde_json::from_value(value).map_err(|e| format!("Backup could not be read: {e}"))?;
        if backup.state.roadmap_id != backup.roadmap.id {
            return Err("Backup is inconsistent".into());
        }
        Roadmap::parse(&serde_json::to_string(&backup.roadmap).unwrap_or_default())?;
        Ok(Imported::Backup(Box::new(backup)))
    } else {
        Roadmap::parse(text)?;
        Ok(Imported::Roadmap(text.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("roadmap-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn state_round_trips_through_disk() {
        let rm = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("roundtrip"));
        let mut st = store.load_state(&rm);
        assert_eq!(st.roadmap_id, rm.id);
        st.start = Some(d(2026, 11, 9));
        st.topics.insert("w1.g0.i0".into(), d(2026, 11, 10));
        st.builds.insert(1, d(2026, 11, 14));
        st.off_weeks.insert(2, OffKind::Exam);
        st.ships.insert(1, Ship { url: "https://github.com/a/b".into(), date: Some(d(2026, 11, 15)) });
        st.add_minutes(d(2026, 11, 10), 90);
        store.save_state(&st).unwrap();
        let back = store.load_state(&rm);
        assert_eq!(back, st);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn time_log_helpers() {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        st.add_minutes(d(2026, 11, 10), 30);
        st.add_minutes(d(2026, 11, 10), 45);
        st.add_minutes(d(2026, 11, 11), 60);
        st.add_minutes(d(2026, 11, 11), 0);
        assert_eq!(st.minutes_on(d(2026, 11, 10)), 75);
        assert_eq!(st.minutes_between(d(2026, 11, 9), d(2026, 11, 15)), 135);
        assert_eq!(st.undo_last_minutes(d(2026, 11, 10)), Some(45));
        assert_eq!(st.minutes_on(d(2026, 11, 10)), 30);
        assert_eq!(st.undo_last_minutes(d(2026, 11, 12)), None);
    }

    #[test]
    fn backup_and_roadmap_imports_are_told_apart() {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        st.client_won = true;
        let backup = make_backup(&rm, &st);
        match parse_import(&backup).unwrap() {
            Imported::Backup(b) => assert!(b.state.client_won),
            _ => panic!("expected backup"),
        }
        assert!(matches!(parse_import(crate::roadmap::DEFAULT_ROADMAP).unwrap(), Imported::Roadmap(_)));
        assert!(parse_import("{\"hello\":1}").is_err());
        assert!(parse_import("garbage").is_err());
    }

    #[test]
    fn switching_roadmaps_keeps_old_progress() {
        let rm = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("switch"));
        let mut st = store.load_state(&rm);
        st.client_won = true;
        store.save_state(&st).unwrap();

        let other = r#"{"id":"other","title":"Other","months":[{"title":"M","weeks":[{"n":1,"title":"One"}]}]}"#;
        let (rm2, st2) = store.switch_roadmap(&st, other).unwrap();
        assert_eq!(rm2.id, "other");
        assert!(!st2.client_won);
        assert_eq!(store.load_roadmap().id, "other");

        let (rm3, st3) = store.switch_roadmap(&st2, crate::roadmap::DEFAULT_ROADMAP).unwrap();
        assert_eq!(rm3.id, rm.id);
        assert!(st3.client_won);
        let _ = std::fs::remove_dir_all(store.dir());
    }
}
