//! Everything the user has done, plus loading and saving it.

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::dsa::DsaState;
use crate::roadmap::{builtins, Roadmap};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OffKind {
    /// Exam week: revision only, the plan does not advance.
    Exam,
    /// Extra week spent on the same plan week.
    Catchup,
    /// The roadmap was set aside while another one was active.
    Paused,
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
    /// When the application or reply is due, if there is a date.
    pub deadline: Option<NaiveDate>,
}

/// Reads a deadline typed by hand: `2026-12-04`, `4 Dec`, `Dec 4`, `4 December 2026`.
/// Without a year it is the next time that day comes round (today counts).
/// Blank input means no deadline.
pub fn parse_deadline(text: &str, today: NaiveDate) -> Result<Option<NaiveDate>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Ok(Some(date));
    }
    const MONTHS: [&str; 12] =
        ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let bad = || format!("Could not read \"{text}\" as a date");
    let (mut day, mut month, mut year) = (None, None, None);
    for word in text.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()) {
        let word = word.to_lowercase();
        let word = word.trim_end_matches('.');
        if word.starts_with(|c: char| c.is_ascii_digit()) {
            // "4", "4th", "2026"
            let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            match digits.parse::<i32>() {
                Ok(n) if (1..=31).contains(&n) && day.is_none() => day = Some(n as u32),
                Ok(n) if (2000..=2100).contains(&n) && year.is_none() => year = Some(n),
                _ => return Err(bad()),
            }
        } else if word.len() >= 3 && month.is_none() {
            month = MONTHS.iter().position(|m| m.starts_with(word)).map(|i| i as u32 + 1);
            if month.is_none() {
                return Err(bad());
            }
        } else {
            return Err(bad());
        }
    }
    let (Some(day), Some(month)) = (day, month) else { return Err(bad()) };
    if let Some(year) = year {
        return NaiveDate::from_ymd_opt(year, month, day).map(Some).ok_or_else(|| format!("\"{text}\" is not a real date"));
    }
    (today.year()..today.year() + 5)
        .filter_map(|y| NaiveDate::from_ymd_opt(y, month, day))
        .find(|d| *d >= today)
        .map(Some)
        .ok_or_else(|| format!("\"{text}\" is not a real date"))
}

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
    /// Set while another roadmap is active: the calendar week this one was set aside.
    pub paused_since: Option<i64>,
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

    /// Calendar week (counted from `start`) that `date` falls in.
    pub fn cal_index(&self, date: NaiveDate) -> Option<i64> {
        let start = self.start?;
        Some((date - start).num_days().div_euclid(7))
    }

    /// Whether the plan has begun, so setting it aside costs weeks.
    pub fn is_running(&self, today: NaiveDate) -> bool {
        self.start.is_some_and(|s| today >= s)
    }

    /// This state as it is when put aside on `today`. Exam mode already
    /// covers the time away, so only a plain run needs a mark.
    pub fn paused(&self, today: NaiveDate) -> State {
        let mut st = self.clone();
        if st.is_running(today) && st.exam_since.is_none() {
            st.paused_since = st.cal_index(today);
        }
        st
    }

    /// This state as it is when picked up again on `today`: the weeks away
    /// are recorded as paused, so the plan continues where it stopped.
    pub fn resumed(&self, today: NaiveDate) -> State {
        let mut st = self.clone();
        if let (Some(since), Some(cal)) = (st.paused_since.take(), st.cal_index(today)) {
            crate::plan::close_pause(&mut st, since, cal.max(0), OffKind::Paused);
        }
        st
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

    fn safe_id(roadmap_id: &str) -> String {
        roadmap_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
    }

    fn archive_path(&self, roadmap_id: &str) -> PathBuf {
        self.dir.join(format!("state-{}.json", Self::safe_id(roadmap_id)))
    }

    fn minor_path(&self) -> PathBuf {
        self.dir.join("minor.json")
    }

    fn minor_state_path(&self) -> PathBuf {
        self.dir.join("minor-state.json")
    }

    fn library_dir(&self) -> PathBuf {
        self.dir.join("roadmaps")
    }

    /// The roadmap that was last switched to. Built-in ones come from the
    /// app itself, so an app update refreshes them; others from the saved copy.
    pub fn load_roadmap(&self) -> Roadmap {
        let saved = std::fs::read_to_string(self.roadmap_path()).ok().and_then(|s| Roadmap::parse(&s).ok());
        match saved {
            Some(rm) if !rm.is_minor() => builtins().into_iter().find(|b| b.id == rm.id).unwrap_or(rm),
            _ => Roadmap::default_roadmap(),
        }
    }

    /// The minor roadmap running next to the major one, with its progress.
    pub fn load_minor(&self) -> Option<(Roadmap, State)> {
        let saved = std::fs::read_to_string(self.minor_path()).ok().and_then(|s| Roadmap::parse(&s).ok())?;
        let rm = builtins().into_iter().find(|b| b.id == saved.id).unwrap_or(saved);
        if !rm.is_minor() {
            return None;
        }
        let st = std::fs::read_to_string(self.minor_state_path())
            .ok()
            .and_then(|s| serde_json::from_str::<State>(&s).ok())
            .filter(|st| st.roadmap_id == rm.id)
            .unwrap_or_else(|| State::fresh(&rm));
        Some((rm, st))
    }

    pub fn save_minor_state(&self, state: &State) -> std::io::Result<()> {
        write_atomic(&self.minor_state_path(), &serde_json::to_string(state).unwrap_or_default())
    }

    /// Runs a minor roadmap from the library next to the major one.
    pub fn set_minor(&self, current: Option<&State>, id: &str, today: NaiveDate) -> Result<(Roadmap, State), String> {
        let rm = self.library().into_iter().find(|r| r.id == id).ok_or("That roadmap is not in the list any more")?;
        self.start_minor(current, &serde_json::to_string(&rm).unwrap_or_default(), today)
    }

    /// Runs a minor roadmap next to the major one. The minor it replaces is
    /// set aside from `today`, like a major one, and carries on later where it
    /// stopped. A minor that never ran starts this week (next week from Thursday).
    pub fn start_minor(&self, current: Option<&State>, new_json: &str, today: NaiveDate) -> Result<(Roadmap, State), String> {
        let rm = Roadmap::parse(new_json)?;
        if !rm.is_minor() {
            return Err(format!("\"{}\" is a major roadmap", rm.title));
        }
        if let Some(current) = current.filter(|c| !c.roadmap_id.is_empty()) {
            self.archive(current, today)?;
        }
        self.remember(&rm, new_json);
        write_atomic(&self.minor_path(), new_json).map_err(|e| e.to_string())?;
        let mut state = self.archived_state(&rm.id).map(|s| s.resumed(today)).unwrap_or_else(|| State::fresh(&rm));
        if state.start.is_none() {
            state.start = Some(crate::plan::default_start(today));
        }
        self.save_minor_state(&state).map_err(|e| e.to_string())?;
        Ok((rm, state))
    }

    /// Stops the minor roadmap. Its progress is kept, paused, for later.
    pub fn stop_minor(&self, current: &State, today: NaiveDate) -> Result<(), String> {
        self.archive(current, today)?;
        let _ = std::fs::remove_file(self.minor_state_path());
        std::fs::remove_file(self.minor_path()).map_err(|e| e.to_string())
    }

    /// Keeps a roadmap's progress, paused from `today`, while it is not running.
    fn archive(&self, state: &State, today: NaiveDate) -> Result<(), String> {
        write_atomic(&self.archive_path(&state.roadmap_id), &serde_json::to_string(&state.paused(today)).unwrap_or_default()).map_err(|e| e.to_string())
    }

    /// Keeps a roadmap that is not built in, so it stays in the list after switching away.
    fn remember(&self, rm: &Roadmap, json: &str) {
        if builtins().iter().any(|b| b.id == rm.id) {
            return;
        }
        let _ = std::fs::create_dir_all(self.library_dir());
        let _ = write_atomic(&self.library_dir().join(format!("{}.json", Self::safe_id(&rm.id))), json);
    }

    /// Adds the roadmap in use to the library if it came from an import made
    /// before the library existed.
    pub fn migrate_library(&self) {
        let Ok(json) = std::fs::read_to_string(self.roadmap_path()) else { return };
        if let Ok(rm) = Roadmap::parse(&json) {
            if !self.library_dir().join(format!("{}.json", Self::safe_id(&rm.id))).exists() {
                self.remember(&rm, &json);
            }
        }
    }

    /// Built-in roadmaps followed by imported ones, each id once.
    pub fn library(&self) -> Vec<Roadmap> {
        let mut all = builtins();
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.library_dir())
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect())
            .unwrap_or_default();
        files.sort();
        for path in files {
            if let Some(rm) = std::fs::read_to_string(&path).ok().and_then(|s| Roadmap::parse(&s).ok()) {
                if !all.iter().any(|r| r.id == rm.id) {
                    all.push(rm);
                }
            }
        }
        all
    }

    /// Progress saved for a roadmap that is not the active one.
    pub fn archived_state(&self, roadmap_id: &str) -> Option<State> {
        std::fs::read_to_string(self.archive_path(roadmap_id))
            .ok()
            .and_then(|s| serde_json::from_str::<State>(&s).ok())
            .filter(|s| s.roadmap_id == roadmap_id)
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

    /// Switches to a roadmap from the library.
    pub fn switch_to(&self, current: &State, id: &str, today: NaiveDate) -> Result<(Roadmap, State), String> {
        let rm = self.library().into_iter().find(|r| r.id == id).ok_or("That roadmap is not in the list any more")?;
        self.switch_roadmap(current, &serde_json::to_string(&rm).unwrap_or_default(), today)
    }

    /// Switches to another roadmap. The current one is set aside from `today`
    /// and, when loaded again, carries on from the week it stopped at.
    pub fn switch_roadmap(&self, current: &State, new_json: &str, today: NaiveDate) -> Result<(Roadmap, State), String> {
        let rm = Roadmap::parse(new_json)?;
        if rm.is_minor() {
            return Err(format!("\"{}\" is a minor roadmap. It runs next to your major one", rm.title));
        }
        if !current.roadmap_id.is_empty() {
            self.archive(current, today)?;
        }
        self.remember(&rm, new_json);
        write_atomic(&self.roadmap_path(), new_json).map_err(|e| e.to_string())?;
        let state = self.archived_state(&rm.id).map(|s| s.resumed(today)).unwrap_or_else(|| State::fresh(&rm));
        self.save_state(&state).map_err(|e| e.to_string())?;
        Ok((rm, state))
    }

    fn dsa_path(&self) -> PathBuf {
        self.dir.join("dsa.json")
    }

    pub fn has_dsa(&self) -> bool {
        self.dsa_path().exists()
    }

    /// The DSA log, shared by every roadmap. A missing file starts a fresh
    /// log from `today`. An unreadable one is set aside as `dsa.corrupt.json`.
    pub fn load_dsa(&self, today: NaiveDate) -> DsaState {
        match std::fs::read_to_string(self.dsa_path()) {
            Ok(text) => serde_json::from_str::<DsaState>(&text).unwrap_or_else(|_| {
                let _ = std::fs::rename(self.dsa_path(), self.dir.join("dsa.corrupt.json"));
                DsaState::new(today)
            }),
            Err(_) => DsaState::new(today),
        }
    }

    pub fn save_dsa(&self, dsa: &DsaState) -> std::io::Result<()> {
        write_atomic(&self.dsa_path(), &serde_json::to_string(dsa).unwrap_or_default())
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

/// A full backup: the roadmap, the progress made on it, the minor roadmap
/// with its progress and the DSA log. The LeetCode login is never part of it.
#[derive(Serialize, Deserialize)]
pub struct Backup {
    pub app: String,
    pub roadmap: Roadmap,
    pub state: State,
    /// Missing in backups made before the DSA log existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsa: Option<DsaState>,
    /// Missing when no minor roadmap was running, and in backups made before minors existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minor: Option<Track>,
}

/// A roadmap together with the progress made on it.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Track {
    pub roadmap: Roadmap,
    pub state: State,
}

pub const BACKUP_TAG: &str = "roadmap-tracker-backup-v1";

pub fn make_backup(roadmap: &Roadmap, state: &State, dsa: &DsaState, minor: Option<(&Roadmap, &State)>) -> String {
    let minor = minor.map(|(rm, st)| Track { roadmap: rm.clone(), state: st.clone() });
    serde_json::to_string_pretty(&Backup { app: BACKUP_TAG.into(), roadmap: roadmap.clone(), state: state.clone(), dsa: Some(dsa.clone()), minor })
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
        if backup.state.roadmap_id != backup.roadmap.id || backup.roadmap.is_minor() {
            return Err("Backup is inconsistent".into());
        }
        Roadmap::parse(&serde_json::to_string(&backup.roadmap).unwrap_or_default())?;
        if let Some(minor) = &backup.minor {
            if minor.state.roadmap_id != minor.roadmap.id || !minor.roadmap.is_minor() {
                return Err("Backup is inconsistent".into());
            }
            Roadmap::parse(&serde_json::to_string(&minor.roadmap).unwrap_or_default())?;
        }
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
        let backup = make_backup(&rm, &st, &DsaState::new(d(2026, 11, 28)), None);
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
        let (rm2, st2) = store.switch_roadmap(&st, other, d(2026, 11, 10)).unwrap();
        assert_eq!(rm2.id, "other");
        assert!(!st2.client_won);
        assert_eq!(store.load_roadmap().id, "other");

        let (rm3, st3) = store.switch_roadmap(&st2, crate::roadmap::DEFAULT_ROADMAP, d(2026, 11, 10)).unwrap();
        assert_eq!(rm3.id, rm.id);
        assert!(st3.client_won);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    fn ship(url: &str) -> Ship {
        Ship { url: url.into(), date: None }
    }

    #[test]
    fn state_files_from_before_this_version_still_load() {
        let old = r#"{"version":1,"roadmap_id":"ai-freelancing-m1-3","start":"2026-11-09","off_weeks":{"2":"exam"},
            "outreach":[{"id":1,"name":"Acme","channel":"Email","note":"","status":0,"date":"2026-11-12"}],
            "next_outreach_id":2,"settings":{"reminders":true}}"#;
        let st: State = serde_json::from_str(old).unwrap();
        assert_eq!(st.paused_since, None);
        assert_eq!(st.outreach[0].deadline, None);
        assert_eq!(st.off_weeks.get(&2), Some(&OffKind::Exam));
        assert!(st.settings.reminders);
    }

    #[test]
    fn deadline_round_trips() {
        let rm = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("deadline"));
        let mut st = store.load_state(&rm);
        st.outreach.push(Outreach { id: 1, name: "Google".into(), deadline: Some(d(2026, 12, 4)), ..Outreach::default() });
        st.outreach.push(Outreach { id: 2, name: "Other".into(), ..Outreach::default() });
        store.save_state(&st).unwrap();
        let back = store.load_state(&rm);
        assert_eq!(back.outreach[0].deadline, Some(d(2026, 12, 4)));
        assert_eq!(back.outreach[1].deadline, None);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn deadlines_are_read_in_the_forms_people_type() {
        let today = d(2026, 11, 30);
        assert_eq!(parse_deadline("2026-12-04", today), Ok(Some(d(2026, 12, 4))));
        assert_eq!(parse_deadline("4 Dec", today), Ok(Some(d(2026, 12, 4))));
        assert_eq!(parse_deadline("4 dec", today), Ok(Some(d(2026, 12, 4))));
        assert_eq!(parse_deadline("Dec 4", today), Ok(Some(d(2026, 12, 4))));
        assert_eq!(parse_deadline("4th December", today), Ok(Some(d(2026, 12, 4))));
        assert_eq!(parse_deadline("4 Dec 2027", today), Ok(Some(d(2027, 12, 4))));
        assert_eq!(parse_deadline("30 Aug", today), Ok(Some(d(2027, 8, 30))));
        // Today still counts, yesterday's date means next year.
        assert_eq!(parse_deadline("30 Nov", today), Ok(Some(today)));
        assert_eq!(parse_deadline("29 Nov", today), Ok(Some(d(2027, 11, 29))));
        // 29 Feb is found in the next leap year.
        assert_eq!(parse_deadline("29 Feb", today), Ok(Some(d(2028, 2, 29))));
        assert_eq!(parse_deadline("   ", today), Ok(None));
        for bad in ["soon", "31 Feb 2027", "Dec", "4", "13/13", "4 Dec 5 Jan", "0 Dec"] {
            assert!(parse_deadline(bad, today).is_err(), "{bad} should not parse");
        }
    }

    #[test]
    fn leaving_a_roadmap_pauses_it_and_it_resumes_on_the_same_week() {
        let free = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("pause"));
        let mut st = store.load_state(&free);
        st.start = Some(d(2026, 11, 30));
        st.ships.insert(1, ship("https://github.com/me/r"));
        store.save_state(&st).unwrap();

        // Plan week 2 on Wed 9 Dec.
        let left = d(2026, 12, 9);
        let before = crate::plan::Plan::new(&free, &st, left);
        assert_eq!(before.focus_week().unwrap().week.n, 2);
        assert_eq!(before.streak(), 1);
        let behind_before = before.behind_weeks();

        let (rm, intern) = store.switch_to(&st, "summer-internship-2027", left).unwrap();
        assert_eq!(rm.id, "summer-internship-2027");
        assert_eq!(intern.start, None, "the other roadmap starts fresh");
        assert_eq!(store.load_roadmap().id, "summer-internship-2027");
        assert_eq!(store.archived_state(&free.id).unwrap().paused_since, Some(1));

        // Five weeks later, back to the first one.
        let back = d(2027, 1, 13);
        let (rm, resumed) = store.switch_to(&intern, &free.id, back).unwrap();
        assert_eq!(rm.id, free.id);
        assert_eq!(resumed.paused_since, None);
        assert_eq!(resumed.off_weeks.len(), 5);
        assert!(resumed.off_weeks.values().all(|k| *k == OffKind::Paused));
        assert_eq!(resumed.off_weeks.keys().copied().collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
        assert_eq!(resumed.ships.len(), 1);

        let after = crate::plan::Plan::new(&free, &resumed, back);
        assert_eq!(after.phase(), crate::plan::Phase::Active { slot: 1, extended: false });
        assert_eq!(after.focus_week().unwrap().week.n, 2);
        assert_eq!(after.streak(), 1, "the weeks away do not break the streak");
        assert_eq!(after.behind_weeks(), behind_before);
        // The plan ends 5 weeks later than the 21 Feb it would have.
        assert_eq!(after.finish_date(), Some(d(2027, 3, 28)));
        // The internship plan was saved while it was away, with no weeks lost.
        assert_eq!(store.archived_state("summer-internship-2027").unwrap().paused_since, None);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn pausing_costs_nothing_before_the_start_or_in_exam_mode() {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        assert_eq!(st.paused(d(2026, 12, 1)).paused_since, None, "no start date yet");
        st.start = Some(d(2026, 12, 7));
        assert_eq!(st.paused(d(2026, 12, 1)).paused_since, None, "start date is in the future");
        assert_eq!(st.paused(d(2026, 12, 7)).paused_since, Some(0));
        st.exam_since = Some(0);
        assert_eq!(st.paused(d(2026, 12, 14)).paused_since, None, "exam mode already covers the time away");
        // Coming back the same day changes nothing.
        let mut same = State::fresh(&rm);
        same.start = Some(d(2026, 12, 7));
        let round = same.paused(d(2026, 12, 9)).resumed(d(2026, 12, 9));
        assert!(round.off_weeks.is_empty() && round.paused_since.is_none());
    }

    #[test]
    fn imported_roadmaps_join_the_library() {
        let free = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("library"));
        let ids = |s: &Storage| s.library().into_iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(&store), ["ai-freelancing-m1-3", "summer-internship-2027", "servers-devops-minor", "llm-finetuning-minor"]);

        let other = r#"{"id":"my own/plan","title":"Mine","months":[{"title":"M","weeks":[{"n":1,"title":"One"}]}]}"#;
        let st = store.load_state(&free);
        let (_, st2) = store.switch_roadmap(&st, other, d(2026, 12, 1)).unwrap();
        assert_eq!(ids(&store), ["ai-freelancing-m1-3", "summer-internship-2027", "servers-devops-minor", "llm-finetuning-minor", "my own/plan"]);
        assert!(store.dir().join("roadmaps").join("my_own_plan.json").exists());

        // Switching away keeps it in the list, and a built-in id is never duplicated.
        store.switch_to(&st2, "summer-internship-2027", d(2026, 12, 1)).unwrap();
        assert_eq!(ids(&store).len(), 5);
        store.switch_roadmap(&State::fresh(&free), crate::roadmap::DEFAULT_ROADMAP, d(2026, 12, 1)).unwrap();
        assert_eq!(ids(&store).len(), 5);
        assert!(store.switch_to(&st2, "nothing", d(2026, 12, 1)).is_err());
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn a_custom_roadmap_from_before_the_library_is_migrated() {
        let store = Storage::new(temp_dir("migrate"));
        let other = r#"{"id":"custom","title":"Custom","months":[{"weeks":[{"n":1}]}]}"#;
        std::fs::write(store.dir().join("roadmap.json"), other).unwrap();
        assert_eq!(store.library().len(), 4);
        store.migrate_library();
        assert!(store.library().iter().any(|r| r.id == "custom"));
        assert_eq!(store.load_roadmap().id, "custom");
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn built_in_roadmaps_always_come_from_the_app() {
        let store = Storage::new(temp_dir("fresh-builtin"));
        // A saved copy of a built-in (say from an older app version) is ignored.
        std::fs::write(store.dir().join("roadmap.json"), r#"{"id":"summer-internship-2027","title":"Old copy","months":[{"weeks":[{"n":1}]}]}"#).unwrap();
        assert_eq!(store.load_roadmap().weeks().len(), 20);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn backups_carry_the_dsa_log_and_old_ones_still_import() {
        let rm = Roadmap::default_roadmap();
        let st = State::fresh(&rm);
        let mut dsa = DsaState::new(d(2026, 11, 28));
        dsa.toggle_manual("two-sum", d(2026, 11, 29));
        let backup = make_backup(&rm, &st, &dsa, None);
        match parse_import(&backup).unwrap() {
            Imported::Backup(b) => assert_eq!(b.dsa, Some(dsa.clone())),
            _ => panic!("expected backup"),
        }
        // A backup from 0.2.0 has no "dsa" key.
        let mut value: serde_json::Value = serde_json::from_str(&backup).unwrap();
        value.as_object_mut().unwrap().remove("dsa");
        match parse_import(&value.to_string()).unwrap() {
            Imported::Backup(b) => assert!(b.dsa.is_none()),
            _ => panic!("expected backup"),
        }
    }

    #[test]
    fn the_leetcode_login_is_never_in_a_backup() {
        let rm = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("secret"));
        let secret = "SECRET-SESSION-VALUE.abc123";
        let csrf = "SECRET-CSRF-VALUE";
        crate::leetcode::save_session(store.dir(), &crate::leetcode::Session::new(secret, csrf).unwrap()).unwrap();
        let mut dsa = store.load_dsa(d(2026, 11, 28));
        dsa.leetcode.username = "sample-user".into();
        dsa.leetcode.last_error = "Log in again for a full sync".into();
        dsa.toggle_manual("two-sum", d(2026, 11, 29));
        store.save_dsa(&dsa).unwrap();
        let mut st = store.load_state(&rm);
        st.settings.github_user = "octocat".into();

        let backup = make_backup(&rm, &st, &dsa, None);
        assert!(backup.contains("sample-user"), "the account name is fine, it is public");
        for needle in [secret, csrf, "LEETCODE_SESSION", "csrftoken", "leetcode_session"] {
            assert!(!backup.contains(needle), "backup must not contain {needle}");
        }
        // Nor does the DSA log or the state file on disk.
        for file in ["dsa.json", "state.json"] {
            let text = std::fs::read_to_string(store.dir().join(file)).unwrap_or_default();
            assert!(!text.contains(secret) && !text.contains(csrf), "{file} must not hold the login");
        }
        // And what is read back from a backup carries no login either.
        let Imported::Backup(b) = parse_import(&backup).unwrap() else { panic!("expected backup") };
        assert!(!serde_json::to_string(&b.dsa).unwrap().contains(secret));
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn the_dsa_log_starts_fresh_once_and_survives_roadmap_switches() {
        let free = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("dsa-log"));
        let first = store.load_dsa(d(2026, 11, 28));
        assert_eq!(first.baseline, d(2026, 11, 28));
        // Nothing is saved until the first change, so a different day gives a different start.
        assert_eq!(store.load_dsa(d(2026, 11, 29)).baseline, d(2026, 11, 29));
        let mut dsa = first;
        dsa.toggle_manual("two-sum", d(2026, 11, 29));
        store.save_dsa(&dsa).unwrap();
        // Once saved, the baseline stays.
        let back = store.load_dsa(d(2026, 12, 20));
        assert_eq!(back, dsa);
        assert_eq!(back.baseline, d(2026, 11, 28));
        // Switching roadmaps leaves it alone.
        let st = store.load_state(&free);
        store.switch_to(&st, "summer-internship-2027", d(2026, 12, 1)).unwrap();
        assert_eq!(store.load_dsa(d(2026, 12, 20)), dsa);
        // An unreadable file is set aside, not silently kept.
        std::fs::write(store.dir().join("dsa.json"), "{broken").unwrap();
        assert!(store.load_dsa(d(2026, 12, 21)).solved.is_empty());
        assert!(store.dir().join("dsa.corrupt.json").exists());
        let _ = std::fs::remove_dir_all(store.dir());
    }

    const MINOR: &str = "servers-devops-minor";
    const OTHER_MINOR: &str = "llm-finetuning-minor";

    #[test]
    fn a_minor_runs_next_to_the_major_and_survives_major_switches() {
        let free = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("minor"));
        assert!(store.load_minor().is_none());
        let mut major = store.load_state(&free);
        major.start = Some(d(2026, 11, 30));
        store.save_state(&major).unwrap();

        // Tuesday: the minor starts this week.
        let (rm, mut minor) = store.set_minor(None, MINOR, d(2026, 12, 1)).unwrap();
        assert!(rm.is_minor());
        assert_eq!(minor.start, Some(d(2026, 11, 30)));
        minor.topics.insert("w1.g0.i0".into(), d(2026, 12, 1));
        store.save_minor_state(&minor).unwrap();
        let (back_rm, back) = store.load_minor().unwrap();
        assert_eq!(back_rm.id, MINOR);
        assert_eq!(back, minor);

        // Switching the major leaves the minor alone, unpaused.
        let (rm2, _) = store.switch_to(&major, "summer-internship-2027", d(2026, 12, 9)).unwrap();
        assert_eq!(rm2.id, "summer-internship-2027");
        let (_, still) = store.load_minor().unwrap();
        assert_eq!(still, minor);
        assert_eq!(still.paused_since, None);
        assert_eq!(store.load_roadmap().id, "summer-internship-2027");
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn majors_and_minors_keep_to_their_own_slot() {
        let free = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("kinds"));
        let st = store.load_state(&free);
        assert!(store.switch_to(&st, MINOR, d(2026, 12, 1)).is_err());
        assert!(store.switch_roadmap(&st, crate::roadmap::DEVOPS_ROADMAP, d(2026, 12, 1)).is_err());
        assert!(store.set_minor(None, "summer-internship-2027", d(2026, 12, 1)).is_err());
        assert!(store.load_minor().is_none());
        assert_eq!(store.load_roadmap().id, free.id);
        // A minor saved as the major (by hand, say) is not loaded as one.
        std::fs::write(store.dir().join("roadmap.json"), crate::roadmap::DEVOPS_ROADMAP).unwrap();
        assert_eq!(store.load_roadmap().id, free.id);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn a_replaced_or_stopped_minor_pauses_and_resumes_on_the_same_week() {
        let store = Storage::new(temp_dir("minor-pause"));
        // Thursday: the minor starts next Monday.
        let (_, minor) = store.set_minor(None, MINOR, d(2026, 12, 3)).unwrap();
        assert_eq!(minor.start, Some(d(2026, 12, 7)));

        // An imported minor takes its place; the built-in one pauses.
        let other = r#"{"id":"other-minor","kind":"minor","title":"Other","months":[{"weeks":[{"n":1},{"n":2}]}]}"#;
        let (rm, other_st) = store.start_minor(Some(&minor), other, d(2026, 12, 16)).unwrap();
        assert_eq!(rm.id, "other-minor");
        assert_eq!(store.archived_state(MINOR).unwrap().paused_since, Some(1));
        assert!(store.library().iter().any(|r| r.id == "other-minor"));

        // Stopping keeps the progress for later.
        store.stop_minor(&other_st, d(2026, 12, 16)).unwrap();
        assert!(store.load_minor().is_none());
        assert!(store.archived_state("other-minor").is_some());

        // Three weeks after it was put aside, the built-in one carries on at week 2.
        let (rm, back) = store.set_minor(None, MINOR, d(2027, 1, 6)).unwrap();
        assert_eq!(back.start, Some(d(2026, 12, 7)));
        assert_eq!(back.paused_since, None);
        assert_eq!(back.off_weeks.keys().copied().collect::<Vec<_>>(), vec![1, 2, 3]);
        assert_eq!(crate::plan::Plan::new(&rm, &back, d(2027, 1, 6)).focus_week().unwrap().week.n, 2);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn switching_between_two_minors_keeps_each_ones_progress_and_the_major() {
        let free = Roadmap::default_roadmap();
        let store = Storage::new(temp_dir("two-minors"));
        let mut major = store.load_state(&free);
        major.start = Some(d(2026, 11, 30));
        major.notes.insert(1, "major note".into());
        store.save_state(&major).unwrap();
        let major_file = std::fs::read_to_string(store.dir().join("state.json")).unwrap();

        // DevOps runs for two weeks and gets a tick and a note.
        let (_, mut devops) = store.set_minor(None, MINOR, d(2026, 12, 1)).unwrap();
        devops.topics.insert("w1.g0.i0".into(), d(2026, 12, 1));
        devops.notes.insert(1, "devops note".into());
        store.save_minor_state(&devops).unwrap();

        // Fine-Tuning takes the minor slot on Wednesday of week 3: DevOps pauses at week 3.
        let (rm, tuning) = store.set_minor(Some(&devops), OTHER_MINOR, d(2026, 12, 16)).unwrap();
        assert_eq!(rm.id, OTHER_MINOR);
        assert!(rm.is_minor());
        assert_eq!(tuning.roadmap_id, OTHER_MINOR);
        assert_eq!(tuning.start, Some(d(2026, 12, 14)), "a minor that never ran starts this week");
        assert!(tuning.topics.is_empty() && tuning.notes.is_empty(), "nothing leaks across from the other minor");
        let (loaded, loaded_st) = store.load_minor().unwrap();
        assert_eq!((loaded.id.as_str(), loaded_st.roadmap_id.as_str()), (OTHER_MINOR, OTHER_MINOR));
        let paused = store.archived_state(MINOR).unwrap();
        assert_eq!(paused.paused_since, Some(2));
        assert_eq!(paused.topics, devops.topics);
        assert!(store.archived_state(OTHER_MINOR).is_none(), "the running one is not archived yet");

        // Fine-Tuning progresses; the library lists both, and the major never moved.
        let mut tuning = tuning;
        tuning.topics.insert("w1.g0.i0".into(), d(2026, 12, 16));
        store.save_minor_state(&tuning).unwrap();
        assert_eq!(store.library().iter().filter(|r| r.is_minor()).count(), 2);
        assert_eq!(std::fs::read_to_string(store.dir().join("state.json")).unwrap(), major_file);
        assert_eq!(store.load_roadmap().id, free.id);

        // Back to DevOps three weeks later: it carries on at week 3 with its own ticks and note.
        let (rm, back) = store.set_minor(Some(&tuning), MINOR, d(2027, 1, 6)).unwrap();
        assert_eq!(rm.id, MINOR);
        assert_eq!(back.topics, devops.topics);
        assert_eq!(back.notes.get(&1).map(String::as_str), Some("devops note"));
        assert_eq!(back.paused_since, None);
        assert_eq!(back.off_weeks.keys().copied().collect::<Vec<_>>(), vec![2, 3, 4]);
        assert_eq!(crate::plan::Plan::new(&rm, &back, d(2027, 1, 6)).focus_week().unwrap().week.n, 3);
        assert_eq!(store.archived_state(OTHER_MINOR).unwrap().topics, tuning.topics);

        // Stopping the running minor leaves no minor, the other stays paused and the major is untouched.
        store.save_minor_state(&back).unwrap();
        store.stop_minor(&back, d(2027, 1, 7)).unwrap();
        assert!(store.load_minor().is_none());
        assert!(store.archived_state(MINOR).is_some() && store.archived_state(OTHER_MINOR).is_some());
        assert_eq!(std::fs::read_to_string(store.dir().join("state.json")).unwrap(), major_file);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn a_minor_is_not_taken_for_the_other_minors_state() {
        // A stale minor-state.json from the other minor is ignored, not shown as progress.
        let store = Storage::new(temp_dir("stale-minor"));
        let (_, devops) = store.set_minor(None, MINOR, d(2026, 12, 1)).unwrap();
        store.set_minor(Some(&devops), OTHER_MINOR, d(2026, 12, 2)).unwrap();
        std::fs::write(store.dir().join("minor-state.json"), serde_json::to_string(&devops).unwrap()).unwrap();
        let (rm, st) = store.load_minor().unwrap();
        assert_eq!(rm.id, OTHER_MINOR);
        assert_eq!(st.roadmap_id, OTHER_MINOR);
        assert!(st.start.is_none(), "a fresh state, not DevOps' progress");
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn backups_carry_the_minor_and_older_ones_still_import() {
        let rm = Roadmap::default_roadmap();
        let st = State::fresh(&rm);
        let minor_rm = Roadmap::parse(crate::roadmap::DEVOPS_ROADMAP).unwrap();
        let mut minor_st = State::fresh(&minor_rm);
        minor_st.notes.insert(1, "ssh -i".into());
        let dsa = DsaState::new(d(2026, 11, 28));
        let backup = make_backup(&rm, &st, &dsa, Some((&minor_rm, &minor_st)));
        match parse_import(&backup).unwrap() {
            Imported::Backup(b) => {
                let minor = b.minor.unwrap();
                assert_eq!(minor.roadmap.id, MINOR);
                assert_eq!(minor.state, minor_st);
            }
            _ => panic!("expected backup"),
        }
        // No minor running: the key is left out, as in older backups.
        let plain = make_backup(&rm, &st, &dsa, None);
        assert!(!plain.contains("\"minor\""));
        assert!(matches!(parse_import(&plain).unwrap(), Imported::Backup(b) if b.minor.is_none()));
        // A minor in the major's place is refused.
        let wrong = make_backup(&minor_rm, &minor_st, &dsa, None);
        assert!(parse_import(&wrong).is_err());
    }
}
