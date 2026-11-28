//! The DSA log: which problems are solved and when, the bundled problem
//! sheets, and the numbers derived from them (progress, daily streak, week
//! goals).
//!
//! The log is kept apart from the roadmap progress (`dsa.json`), so switching
//! roadmaps does not touch it. It starts empty: `baseline` is the day it was
//! created, and only solves from that day on are counted.

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use crate::plan::{monday_of, Plan};

pub const SHEETS_JSON: &str = include_str!("../assets/dsa/sheets.json");

/// The sheet shown first.
pub const DEFAULT_SHEET: &str = "neetcode150";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    /// 0 easy, 1 medium, 2 hard, as the UI wants it.
    pub fn code(self) -> i32 {
        self as i32
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub title: String,
    pub difficulty: Difficulty,
    #[serde(default)]
    pub lc_id: Option<u32>,
    /// NeetCode's pattern name, when NeetCode lists the problem.
    #[serde(default)]
    pub pattern: Option<String>,
    /// YouTube id of the video walkthrough.
    #[serde(default)]
    pub video: Option<String>,
    /// For problems that are not on LeetCode.
    #[serde(default)]
    pub url: Option<String>,
    /// LeetCode Premium.
    #[serde(default)]
    pub premium: bool,
}

impl Problem {
    pub fn link(&self, slug: &str) -> String {
        self.url.clone().unwrap_or_else(|| format!("https://leetcode.com/problems/{slug}/"))
    }

    pub fn video_link(&self) -> String {
        self.video.as_ref().map(|v| format!("https://www.youtube.com/watch?v={v}")).unwrap_or_default()
    }

    /// Whether the problem is on LeetCode, so a sync can tick it.
    pub fn on_leetcode(&self) -> bool {
        self.url.is_none()
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct Section {
    pub title: String,
    pub problems: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Sheet {
    pub id: String,
    pub title: String,
    pub short: String,
    pub source: String,
    pub sections: Vec<Section>,
}

impl Sheet {
    pub fn slugs(&self) -> impl Iterator<Item = &String> {
        self.sections.iter().flat_map(|s| s.problems.iter())
    }

    pub fn len(&self) -> usize {
        self.sections.iter().map(|s| s.problems.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Deserialize, Debug)]
pub struct Catalog {
    pub problems: BTreeMap<String, Problem>,
    pub sheets: Vec<Sheet>,
}

impl Catalog {
    pub fn parse(json: &str) -> Result<Catalog, String> {
        let catalog: Catalog = serde_json::from_str(json).map_err(|e| format!("Problem sheets could not be read: {e}"))?;
        for sheet in &catalog.sheets {
            if let Some(slug) = sheet.slugs().find(|s| !catalog.problems.contains_key(*s)) {
                return Err(format!("Sheet {} lists {slug}, which is not in the catalog", sheet.id));
            }
        }
        Ok(catalog)
    }

    /// The sheets that ship with the app.
    pub fn bundled() -> &'static Catalog {
        static CATALOG: OnceLock<Catalog> = OnceLock::new();
        CATALOG.get_or_init(|| Catalog::parse(SHEETS_JSON).expect("bundled problem sheets are valid"))
    }

    pub fn sheet(&self, id: &str) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.id == id)
    }

    pub fn problem(&self, slug: &str) -> Option<&Problem> {
        self.problems.get(slug)
    }
}

/// How a problem came to be ticked.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Ticked by hand.
    #[default]
    Manual,
    /// Found among the accepted submissions on LeetCode.
    Sync,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Solve {
    pub date: NaiveDate,
    #[serde(default)]
    pub source: Source,
    /// Kept for problems that are in no sheet, so they can still be named.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

/// LeetCode's own solved counts by difficulty.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Totals {
    pub easy: u32,
    pub medium: u32,
    pub hard: u32,
}

impl Totals {
    pub fn all(&self) -> u32 {
        self.easy + self.medium + self.hard
    }
}

/// What is known about the connected LeetCode account. Never holds the login itself.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct LeetCode {
    pub username: String,
    /// Unix seconds of the last sync that worked, 0 if none.
    pub last_sync: i64,
    /// Short message about the last failed sync, empty if it worked.
    pub last_error: String,
    /// The last sync only saw the public list because the login has expired.
    pub partial: bool,
    /// Solved on LeetCode in total, from the account's profile.
    pub lifetime: Totals,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct DsaState {
    pub version: u32,
    /// The day the log was created. Nothing before it counts.
    pub baseline: NaiveDate,
    /// Problem slug (or `tuf:…` for problems outside LeetCode) -> when it was solved.
    pub solved: BTreeMap<String, Solve>,
    pub active_sheet: String,
    /// Sections that are open in the list, as `<sheet id>/<section index>`.
    pub open_sections: BTreeSet<String>,
    pub leetcode: LeetCode,
}

impl Default for DsaState {
    fn default() -> Self {
        DsaState::new(NaiveDate::default())
    }
}

/// Done and total of some set of problems.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub done: usize,
    pub total: usize,
}

impl Counts {
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            self.done as f32 / self.total as f32
        }
    }
}

/// Progress through a list of problems, with the split by difficulty.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub all: Counts,
    pub easy: Counts,
    pub medium: Counts,
    pub hard: Counts,
}

/// One day of the solve heatmap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeatDay {
    pub date: NaiveDate,
    pub count: u32,
    pub future: bool,
}

impl DsaState {
    pub fn new(baseline: NaiveDate) -> DsaState {
        DsaState {
            version: 1,
            baseline,
            solved: BTreeMap::new(),
            active_sheet: DEFAULT_SHEET.to_string(),
            open_sections: BTreeSet::new(),
            leetcode: LeetCode::default(),
        }
    }

    pub fn is_solved(&self, slug: &str) -> bool {
        self.solved.contains_key(slug)
    }

    pub fn solved_on(&self, date: NaiveDate) -> usize {
        self.solved.values().filter(|s| s.date == date).count()
    }

    /// Consecutive days with at least one solve. Today without a solve yet
    /// does not break it: the streak is only lost once the day is over.
    pub fn daily_streak(&self, today: NaiveDate) -> u32 {
        let days: BTreeSet<NaiveDate> = self.solved.values().map(|s| s.date).collect();
        let mut day = if days.contains(&today) { today } else { today - Duration::days(1) };
        let mut streak = 0;
        while days.contains(&day) {
            streak += 1;
            day -= Duration::days(1);
        }
        streak
    }

    /// Solves per day for the last `weeks` weeks (Monday first, oldest day first),
    /// ending with the Sunday of this week.
    pub fn heatmap(&self, today: NaiveDate, weeks: usize) -> Vec<HeatDay> {
        let mut per_day: BTreeMap<NaiveDate, u32> = BTreeMap::new();
        for s in self.solved.values() {
            *per_day.entry(s.date).or_default() += 1;
        }
        let first = monday_of(today) - Duration::days(7 * (weeks as i64 - 1).max(0));
        (0..weeks as i64 * 7)
            .map(|i| {
                let date = first + Duration::days(i);
                HeatDay { date, count: per_day.get(&date).copied().unwrap_or(0), future: date > today }
            })
            .collect()
    }

    /// Done / total of the given problems, with the split by difficulty.
    pub fn progress<'a>(&self, catalog: &Catalog, slugs: impl IntoIterator<Item = &'a String>) -> Progress {
        let mut p = Progress::default();
        for slug in slugs {
            let Some(problem) = catalog.problem(slug) else { continue };
            let solved = self.is_solved(slug);
            let by_difficulty = match problem.difficulty {
                Difficulty::Easy => &mut p.easy,
                Difficulty::Medium => &mut p.medium,
                Difficulty::Hard => &mut p.hard,
            };
            by_difficulty.total += 1;
            p.all.total += 1;
            if solved {
                by_difficulty.done += 1;
                p.all.done += 1;
            }
        }
        p
    }

    pub fn sheet_progress(&self, catalog: &Catalog, sheet: &Sheet) -> Progress {
        self.progress(catalog, sheet.slugs())
    }

    pub fn section_progress(&self, catalog: &Catalog, section: &Section) -> Progress {
        self.progress(catalog, section.problems.iter())
    }

    /// Everything solved since the fresh start by difficulty, plus the
    /// number of problems that are in no sheet (so have no difficulty).
    pub fn solved_split(&self, catalog: &Catalog) -> (Totals, u32) {
        let mut totals = Totals::default();
        let mut other = 0;
        for slug in self.solved.keys() {
            match catalog.problem(slug).map(|p| p.difficulty) {
                Some(Difficulty::Easy) => totals.easy += 1,
                Some(Difficulty::Medium) => totals.medium += 1,
                Some(Difficulty::Hard) => totals.hard += 1,
                None => other += 1,
            }
        }
        (totals, other)
    }

    /// The first `n` unsolved problems of a sheet, in sheet order. With
    /// `patterns` given, only problems of those patterns.
    pub fn next_unsolved<'a>(&self, catalog: &'a Catalog, sheet: &'a Sheet, patterns: &[String], n: usize) -> Vec<&'a String> {
        sheet
            .slugs()
            .filter(|slug| !self.is_solved(slug))
            .filter(|slug| patterns.is_empty() || catalog.problem(slug).and_then(|p| p.pattern.as_ref()).is_some_and(|p| patterns.contains(p)))
            .take(n)
            .collect()
    }

    /// Solves dated from `from` to `to` (both included) in the given patterns.
    /// No patterns means any problem, including ones that are in no sheet.
    pub fn solves_between(&self, catalog: &Catalog, patterns: &[String], from: NaiveDate, to: NaiveDate) -> usize {
        self.solved
            .iter()
            .filter(|(_, s)| s.date >= from && s.date <= to)
            .filter(|(slug, _)| {
                patterns.is_empty() || catalog.problem(slug).and_then(|p| p.pattern.as_ref()).is_some_and(|p| patterns.contains(p))
            })
            .count()
    }

    /// Ticks a problem by hand, or unticks it. Returns whether it is solved now.
    pub fn toggle_manual(&mut self, slug: &str, today: NaiveDate) -> bool {
        if self.solved.remove(slug).is_some() {
            return false;
        }
        self.solved.insert(slug.to_string(), Solve { date: today, source: Source::Manual, title: String::new() });
        true
    }

    /// Adds solves found on LeetCode: `(slug, date, title)`. Dates before the
    /// fresh start are ignored. A problem that is already ticked keeps the
    /// earlier of the two dates. Returns how many problems are new.
    pub fn merge_sync(&mut self, found: impl IntoIterator<Item = (String, NaiveDate, String)>) -> usize {
        let mut added = 0;
        for (slug, date, title) in found {
            if date < self.baseline {
                continue;
            }
            let title = if self.solved.contains_key(&slug) { String::new() } else { title };
            match self.solved.get_mut(&slug) {
                Some(existing) => {
                    if date <= existing.date {
                        existing.date = date;
                        existing.source = Source::Sync;
                    }
                }
                None => {
                    self.solved.insert(slug, Solve { date, source: Source::Sync, title });
                    added += 1;
                }
            }
        }
        added
    }

    pub fn toggle_section(&mut self, key: &str) {
        if !self.open_sections.remove(key) {
            self.open_sections.insert(key.to_string());
        }
    }
}

/// The log together with the sheets, for the views that need both.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub state: &'a DsaState,
    pub catalog: &'a Catalog,
}

impl<'a> View<'a> {
    pub fn new(state: &'a DsaState, catalog: &'a Catalog) -> View<'a> {
        View { state, catalog }
    }

    /// (solved, target) for a week's DSA goal, counting solves dated inside
    /// that plan week. (0, 0) when the week has no goal.
    pub fn week_counts(&self, plan: &Plan, n: u32) -> (usize, u32) {
        let Some(w) = plan.rm.week(n) else { return (0, 0) };
        let target = w.week.dsa_target;
        if target == 0 {
            return (0, 0);
        }
        let done = plan
            .week_dates(n)
            .map(|(from, to)| self.state.solves_between(self.catalog, &w.week.dsa, from, to))
            .unwrap_or(0);
        (done, target)
    }

    pub fn active_sheet(&self) -> &'a Sheet {
        self.catalog.sheet(&self.state.active_sheet).or_else(|| self.catalog.sheet(DEFAULT_SHEET)).unwrap_or(&self.catalog.sheets[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roadmap::{Roadmap, INTERNSHIP_ROADMAP};
    use crate::state::State;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn found(slug: &str, date: NaiveDate) -> (String, NaiveDate, String) {
        (slug.to_string(), date, String::new())
    }

    #[test]
    fn sheets_have_the_expected_sizes() {
        let c = Catalog::bundled();
        let sizes: Vec<(&str, usize)> = c.sheets.iter().map(|s| (s.id.as_str(), s.len())).collect();
        assert_eq!(
            sizes,
            [
                ("neetcode150", 150),
                ("blind75", 75),
                ("neetcode-all", 450),
                ("grind75", 75),
                ("leetcode75", 75),
                ("top-interview-150", 150),
                // takeUforward replaced the old 191-problem list with this 179-problem one.
                ("striver-sde", 179),
            ]
        );
    }

    #[test]
    fn every_sheet_problem_exists_and_none_repeats() {
        let c = Catalog::bundled();
        for sheet in &c.sheets {
            let mut seen = BTreeSet::new();
            for slug in sheet.slugs() {
                assert!(c.problems.contains_key(slug), "{} lists {slug}, which has no entry", sheet.id);
                assert!(seen.insert(slug), "{} lists {slug} twice", sheet.id);
            }
            assert!(sheet.sections.iter().all(|s| !s.problems.is_empty()), "{} has an empty section", sheet.id);
        }
        // The catalog holds nothing that no sheet uses.
        let used: BTreeSet<&String> = c.sheets.iter().flat_map(|s| s.slugs()).collect();
        assert_eq!(used.len(), c.problems.len());
    }

    #[test]
    fn neetcode_150_and_blind_75_are_subsets_of_the_full_list() {
        let c = Catalog::bundled();
        let all: BTreeSet<&String> = c.sheet("neetcode-all").unwrap().slugs().collect();
        for id in ["neetcode150", "blind75"] {
            assert!(c.sheet(id).unwrap().slugs().all(|s| all.contains(s)), "{id} should be inside NeetCode All");
        }
        let blind: Vec<&String> = c.sheet("blind75").unwrap().slugs().collect();
        let nc150: BTreeSet<&String> = c.sheet("neetcode150").unwrap().slugs().collect();
        assert!(blind.iter().all(|s| nc150.contains(*s)));
    }

    #[test]
    fn problem_entries_are_complete() {
        let c = Catalog::bundled();
        for (slug, p) in &c.problems {
            assert!(!p.title.is_empty(), "{slug} has no title");
            if let Some(key) = slug.strip_prefix("tuf:") {
                assert!(!key.is_empty() && p.url.as_ref().is_some_and(|u| u.starts_with("https://")), "{slug} needs a url");
                assert!(p.lc_id.is_none());
            } else {
                assert!(p.url.is_none(), "{slug} is on LeetCode and needs no url");
                assert!(p.lc_id.is_some(), "{slug} has no LeetCode id");
            }
            if let Some(v) = &p.video {
                assert_eq!(v.len(), 11, "{slug} video id {v}");
            }
        }
        assert_eq!(c.problem("two-sum").unwrap().link("two-sum"), "https://leetcode.com/problems/two-sum/");
        assert_eq!(c.problem("two-sum").unwrap().lc_id, Some(1));
        assert_eq!(c.problem("two-sum").unwrap().pattern.as_deref(), Some("Arrays & Hashing"));
        assert_eq!(c.problem("binary-search").unwrap().lc_id, Some(704));
        assert!(c.problem("tuf:dijkstra-s-algorithm").unwrap().link("x").starts_with("https://takeuforward.org/"));
    }

    #[test]
    fn a_problem_in_several_sheets_is_one_entry() {
        let c = Catalog::bundled();
        let sheets_with = |slug: &str| c.sheets.iter().filter(|s| s.slugs().any(|x| x == slug)).count();
        assert!(sheets_with("two-sum") >= 5);
        let mut st = DsaState::new(d(2026, 11, 28));
        st.toggle_manual("two-sum", d(2026, 11, 28));
        let done: Vec<usize> = c.sheets.iter().map(|s| st.sheet_progress(c, s).all.done).collect();
        assert_eq!(done.iter().filter(|n| **n == 1).count(), sheets_with("two-sum"));
        assert_eq!(done.iter().filter(|n| **n == 0).count(), c.sheets.len() - sheets_with("two-sum"));
    }

    #[test]
    fn progress_splits_by_difficulty() {
        let c = Catalog::bundled();
        let sheet = c.sheet("neetcode150").unwrap();
        let st = DsaState::new(d(2026, 11, 28));
        let p = st.sheet_progress(c, sheet);
        assert_eq!(p.all, Counts { done: 0, total: 150 });
        assert_eq!(p.easy.total + p.medium.total + p.hard.total, 150);
        assert_eq!(p.all.fraction(), 0.0);
        let mut st = st;
        st.toggle_manual("two-sum", d(2026, 11, 28));
        st.toggle_manual("trapping-rain-water", d(2026, 11, 28));
        let p = st.sheet_progress(c, sheet);
        assert_eq!((p.all.done, p.easy.done, p.medium.done, p.hard.done), (2, 1, 0, 1));
        let section = &sheet.sections[0];
        assert_eq!(st.section_progress(c, section).all.done, 1);
        let (split, other) = st.solved_split(c);
        assert_eq!((split.easy, split.medium, split.hard, other), (1, 0, 1, 0));
    }

    #[test]
    fn streak_survives_a_day_without_a_solve_until_the_day_is_over() {
        let mut st = DsaState::new(d(2026, 11, 20));
        for day in [20, 21, 22] {
            st.solved.insert(format!("p{day}"), Solve { date: d(2026, 11, day), source: Source::Manual, title: String::new() });
        }
        // Three days in a row, today (the 23rd) has no solve yet: still 3.
        assert_eq!(st.daily_streak(d(2026, 11, 23)), 3);
        // Solving today makes it 4.
        st.solved.insert("p23".into(), Solve { date: d(2026, 11, 23), source: Source::Sync, title: String::new() });
        assert_eq!(st.daily_streak(d(2026, 11, 23)), 4);
        // Once the 24th is over without a solve, it is gone.
        assert_eq!(st.daily_streak(d(2026, 11, 24)), 4, "the 24th is not over yet");
        assert_eq!(st.daily_streak(d(2026, 11, 25)), 0);
        // A gap breaks it: only the days after the gap count.
        st.solved.remove("p22");
        assert_eq!(st.daily_streak(d(2026, 11, 23)), 1);
        // Several solves on one day count once, and no upper goal applies.
        st.solved.insert("a".into(), Solve { date: d(2026, 11, 23), source: Source::Manual, title: String::new() });
        assert_eq!(st.daily_streak(d(2026, 11, 23)), 1);
        assert_eq!(st.solved_on(d(2026, 11, 23)), 2);
        assert_eq!(DsaState::new(d(2026, 11, 20)).daily_streak(d(2026, 11, 23)), 0);
    }

    #[test]
    fn sync_only_counts_solves_from_the_fresh_start() {
        let mut st = DsaState::new(d(2026, 11, 28));
        let added = st.merge_sync([
            found("two-sum", d(2026, 11, 27)),
            found("valid-anagram", d(2026, 11, 28)),
            found("contains-duplicate", d(2026, 11, 30)),
        ]);
        assert_eq!(added, 2);
        assert!(!st.is_solved("two-sum"), "solved the day before the baseline");
        assert_eq!(st.solved["valid-anagram"].source, Source::Sync);
        // Syncing again adds nothing.
        assert_eq!(st.merge_sync([found("valid-anagram", d(2026, 11, 28))]), 0);
    }

    #[test]
    fn manual_and_synced_solves_merge() {
        let mut st = DsaState::new(d(2026, 11, 20));
        // Ticked by hand on the 25th; LeetCode says the first accepted run was on the 22nd.
        st.toggle_manual("two-sum", d(2026, 11, 25));
        assert_eq!(st.merge_sync([found("two-sum", d(2026, 11, 22))]), 0);
        assert_eq!(st.solved["two-sum"], Solve { date: d(2026, 11, 22), source: Source::Sync, title: String::new() });
        // A later accepted run does not move it.
        st.merge_sync([found("two-sum", d(2026, 11, 26))]);
        assert_eq!(st.solved["two-sum"].date, d(2026, 11, 22));
        // A manual tick on a different problem stays manual and untouched by a sync.
        st.toggle_manual("valid-anagram", d(2026, 11, 24));
        st.merge_sync([found("two-sum", d(2026, 11, 22))]);
        assert_eq!(st.solved["valid-anagram"].source, Source::Manual);
        // Toggling takes a tick away again.
        assert!(!st.toggle_manual("valid-anagram", d(2026, 11, 24)));
        assert!(!st.is_solved("valid-anagram"));
        // A problem in no sheet is kept with its title.
        st.merge_sync([("some-new-problem".to_string(), d(2026, 11, 26), "Some New Problem".to_string())]);
        assert_eq!(st.solved["some-new-problem"].title, "Some New Problem");
        assert_eq!(st.solved_split(Catalog::bundled()).1, 1);
    }

    #[test]
    fn next_unsolved_follows_sheet_order_and_patterns() {
        let c = Catalog::bundled();
        let sheet = c.sheet("neetcode150").unwrap();
        let mut st = DsaState::new(d(2026, 11, 28));
        let next = st.next_unsolved(c, sheet, &[], 2);
        assert_eq!(next, ["contains-duplicate", "valid-anagram"]);
        st.toggle_manual("contains-duplicate", d(2026, 11, 28));
        assert_eq!(st.next_unsolved(c, sheet, &[], 1), ["valid-anagram"]);
        let tp = st.next_unsolved(c, sheet, &["Two Pointers".to_string()], 1);
        assert_eq!(c.problem(tp[0]).unwrap().pattern.as_deref(), Some("Two Pointers"));
        assert!(st.next_unsolved(c, sheet, &["No such pattern".to_string()], 3).is_empty());
    }

    #[test]
    fn heatmap_covers_whole_weeks_ending_this_sunday() {
        let mut st = DsaState::new(d(2026, 11, 1));
        st.toggle_manual("a", d(2026, 11, 25));
        st.toggle_manual("b", d(2026, 11, 25));
        st.toggle_manual("c", d(2026, 11, 26));
        let heat = st.heatmap(d(2026, 11, 26), 4); // Thursday
        assert_eq!(heat.len(), 28);
        assert_eq!(heat[0].date, d(2026, 11, 2)); // Monday three weeks back
        assert_eq!(heat[27].date, d(2026, 11, 29)); // this Sunday
        assert_eq!(heat.iter().find(|h| h.date == d(2026, 11, 25)).unwrap().count, 2);
        assert_eq!(heat.iter().find(|h| h.date == d(2026, 11, 26)).unwrap().count, 1);
        assert!(heat[26].future && !heat[24].future, "Saturday is in the future, Thursday is not");
    }

    #[test]
    fn week_goal_counts_solves_in_the_weeks_patterns_and_dates() {
        let c = Catalog::bundled();
        let rm = Roadmap::parse(INTERNSHIP_ROADMAP).unwrap();
        let mut rs = State::fresh(&rm);
        rs.start = Some(d(2026, 11, 30));
        let today = d(2026, 12, 9); // week 2: Arrays & Hashing, Two Pointers, Sliding Window, 20 problems
        let plan = Plan::new(&rm, &rs, today);
        let mut st = DsaState::new(d(2026, 11, 28));
        st.merge_sync([
            found("two-sum", d(2026, 12, 8)),                     // Arrays & Hashing, in week 2
            found("valid-palindrome", d(2026, 12, 9)),            // Two Pointers, in week 2
            found("climbing-stairs", d(2026, 12, 9)),             // 1-D DP: another week's pattern
            found("contains-duplicate", d(2026, 11, 30)),         // right pattern but week 1
            found("trapping-rain-water", d(2026, 12, 13)),        // Two Pointers, last day of week 2
            found("longest-substring-without-repeating-characters", d(2026, 12, 14)), // week 3
        ]);
        let view = View::new(&st, c);
        assert_eq!(view.week_counts(&plan, 2), (3, 20));
        // Week 1 has a goal of 10 problems in Arrays & Hashing.
        assert_eq!(view.week_counts(&plan, 1), (1, 10));
        // Week 12 (mock OAs) and unknown weeks have no goal.
        assert_eq!(view.week_counts(&plan, 12), (0, 0));
        assert_eq!(view.week_counts(&plan, 99), (0, 0));
        // Week 17 counts any problem, including ones in no sheet.
        let plan = Plan::new(&rm, &rs, d(2027, 3, 24));
        let (from, to) = plan.week_dates(17).unwrap();
        let mut st2 = DsaState::new(d(2026, 11, 28));
        st2.merge_sync([("brand-new-problem".to_string(), from, "Brand New".into()), found("two-sum", to)]);
        assert_eq!(View::new(&st2, c).week_counts(&plan, 17), (2, 15));
    }

    #[test]
    fn internship_weeks_name_real_patterns() {
        let c = Catalog::bundled();
        let patterns: BTreeSet<&str> = c.problems.values().filter_map(|p| p.pattern.as_deref()).collect();
        let rm = Roadmap::parse(INTERNSHIP_ROADMAP).unwrap();
        let mut with_goal = 0;
        for w in rm.weeks() {
            for p in &w.week.dsa {
                assert!(patterns.contains(p.as_str()), "week {} names unknown pattern {p}", w.week.n);
            }
            assert!(w.week.dsa.is_empty() || w.week.dsa_target > 0, "week {} has patterns but no target", w.week.n);
            if w.week.dsa_target > 0 {
                with_goal += 1;
            }
        }
        assert_eq!(with_goal, 13);
    }

    #[test]
    fn dsa_log_round_trips_and_old_files_load() {
        let mut st = DsaState::new(d(2026, 11, 28));
        st.toggle_manual("two-sum", d(2026, 11, 29));
        st.merge_sync([("some-new-problem".to_string(), d(2026, 11, 30), "Some New Problem".to_string())]);
        st.open_sections.insert("neetcode150/0".into());
        st.leetcode.username = "someone".into();
        st.leetcode.lifetime = Totals { easy: 3, medium: 2, hard: 1 };
        let json = serde_json::to_string(&st).unwrap();
        assert_eq!(serde_json::from_str::<DsaState>(&json).unwrap(), st);
        // Only the baseline is required.
        let old: DsaState = serde_json::from_str(r#"{"baseline":"2026-11-28"}"#).unwrap();
        assert_eq!(old.active_sheet, DEFAULT_SHEET);
        assert!(old.solved.is_empty());
        assert_eq!(old.leetcode, LeetCode::default());
    }
}
