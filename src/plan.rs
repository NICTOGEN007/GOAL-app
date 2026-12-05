//! Schedule logic: which plan week a date falls in, how exam pauses, catch-up
//! weeks and deferred weeks move things around, and the derived numbers
//! (progress, streak, how far behind).
//!
//! Terms: a *calendar week* is a Monday–Sunday week counted from the start
//! date (0, 1, 2, …). A *slot* is a position in the plan (0 = first week
//! worked on). Off weeks (exam, paused, catch-up) are calendar weeks that do not
//! consume a slot.

use chrono::{Datelike, Duration, NaiveDate};

use crate::roadmap::{Roadmap, Routine, WeekRef};
use crate::state::{OffKind, State};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No start date chosen yet.
    NotStarted,
    /// Start date is in the future.
    Before { days: i64 },
    /// Working on `slot`. `extended` is true in a catch-up week.
    Active { slot: usize, extended: bool },
    /// Exam week. The plan resumes with `next_slot`.
    Paused { next_slot: usize },
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeekStatus {
    Upcoming,
    Current,
    Done,
    /// Its slot has passed and it is not complete.
    Behind,
}

pub struct Plan<'a> {
    pub rm: &'a Roadmap,
    pub st: &'a State,
    pub today: NaiveDate,
    weeks: Vec<WeekRef<'a>>,
    /// Indices into `weeks`, in the order they are worked on.
    order: Vec<usize>,
}

pub fn monday_of(date: NaiveDate) -> NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

/// The Monday a plan starting today should count from: this week, or next
/// week from Thursday on, when most of the week's learning days are gone.
pub fn default_start(today: NaiveDate) -> NaiveDate {
    let weeks = if today.weekday().num_days_from_monday() >= 3 { 1 } else { 0 };
    monday_of(today) + Duration::days(7 * weeks)
}

impl<'a> Plan<'a> {
    pub fn new(rm: &'a Roadmap, st: &'a State, today: NaiveDate) -> Plan<'a> {
        let weeks = rm.weeks();
        let mut order: Vec<usize> = (0..weeks.len()).filter(|&i| !st.deferred.contains(&weeks[i].week.n)).collect();
        // Deferred weeks go to the end, in the order they were deferred.
        for n in &st.deferred {
            if let Some(i) = weeks.iter().position(|w| w.week.n == *n) {
                if !order.contains(&i) {
                    order.push(i);
                }
            }
        }
        Plan { rm, st, today, weeks, order }
    }

    pub fn weeks(&self) -> &[WeekRef<'a>] {
        &self.weeks
    }

    pub fn slot_count(&self) -> usize {
        self.order.len()
    }

    /// Week worked on in the given slot.
    pub fn week_in_slot(&self, slot: usize) -> Option<WeekRef<'a>> {
        self.order.get(slot).map(|&i| self.weeks[i])
    }

    pub fn slot_of_week(&self, n: u32) -> Option<usize> {
        self.order.iter().position(|&i| self.weeks[i].week.n == n)
    }

    pub fn cal_index(&self, date: NaiveDate) -> Option<i64> {
        self.st.cal_index(date)
    }

    fn today_cal(&self) -> i64 {
        self.cal_index(self.today).unwrap_or(0)
    }

    /// Whether a calendar week is an off week. An open-ended exam pause is
    /// assumed to end after the current week when projecting future dates.
    fn off_kind(&self, cal: i64) -> Option<OffKind> {
        if let Some(k) = self.st.off_weeks.get(&cal) {
            return Some(*k);
        }
        match self.st.exam_since {
            Some(since) if cal >= since && cal <= self.today_cal().max(since) => Some(OffKind::Exam),
            _ => None,
        }
    }

    /// Slot that a calendar week works on (or would resume with, if off).
    pub fn slot_of_cal(&self, cal: i64) -> usize {
        if cal <= 0 {
            return 0;
        }
        (0..cal).filter(|c| self.off_kind(*c).is_none()).count()
    }

    /// The calendar week in which `slot` is worked on as a normal week.
    pub fn cal_of_slot(&self, slot: usize) -> i64 {
        let mut cal = 0i64;
        let mut seen = 0usize;
        loop {
            if self.off_kind(cal).is_none() {
                if seen == slot {
                    return cal;
                }
                seen += 1;
            }
            cal += 1;
            if cal > 2000 {
                return cal;
            }
        }
    }

    /// First and last day of a slot, including catch-up weeks spent on it.
    pub fn slot_dates(&self, slot: usize) -> Option<(NaiveDate, NaiveDate)> {
        let start = self.st.start?;
        let cal = self.cal_of_slot(slot);
        let mut first = cal;
        while first > 0 && self.off_kind(first - 1) == Some(OffKind::Catchup) {
            first -= 1;
        }
        Some((start + Duration::days(first * 7), start + Duration::days(cal * 7 + 6)))
    }

    pub fn week_dates(&self, n: u32) -> Option<(NaiveDate, NaiveDate)> {
        self.slot_dates(self.slot_of_week(n)?)
    }

    /// Projected last day of the plan.
    pub fn finish_date(&self) -> Option<NaiveDate> {
        if self.order.is_empty() {
            return None;
        }
        self.slot_dates(self.order.len() - 1).map(|d| d.1)
    }

    pub fn phase(&self) -> Phase {
        let Some(start) = self.st.start else { return Phase::NotStarted };
        if self.today < start {
            return Phase::Before { days: (start - self.today).num_days() };
        }
        let cal = self.today_cal();
        let slot = self.slot_of_cal(cal);
        if slot >= self.order.len() {
            return Phase::Finished;
        }
        match self.off_kind(cal) {
            Some(OffKind::Exam | OffKind::Paused) => Phase::Paused { next_slot: slot },
            Some(OffKind::Catchup) => Phase::Active { slot, extended: true },
            None => Phase::Active { slot, extended: false },
        }
    }

    /// Slot currently in focus: the active one, or the one the plan resumes with.
    pub fn focus_slot(&self) -> Option<usize> {
        match self.phase() {
            Phase::Active { slot, .. } => Some(slot),
            Phase::Paused { next_slot } => Some(next_slot),
            Phase::Before { .. } | Phase::NotStarted => Some(0).filter(|_| !self.order.is_empty()),
            Phase::Finished => None,
        }
    }

    pub fn focus_week(&self) -> Option<WeekRef<'a>> {
        self.focus_slot().and_then(|s| self.week_in_slot(s))
    }

    /// Number of slots whose time has fully passed.
    fn slots_elapsed(&self) -> usize {
        match self.phase() {
            Phase::NotStarted | Phase::Before { .. } => 0,
            Phase::Active { slot, .. } => slot,
            Phase::Paused { next_slot } => next_slot,
            Phase::Finished => self.order.len(),
        }
    }

    // ---- completion ----

    pub fn topics_done(&self, n: u32) -> usize {
        self.rm
            .week(n)
            .map(|w| w.week.topic_keys().iter().filter(|k| self.st.topics.contains_key(*k)).count())
            .unwrap_or(0)
    }

    pub fn is_shipped(&self, n: u32) -> bool {
        self.st.ships.get(&n).is_some_and(|s| !s.url.trim().is_empty())
    }

    /// (done, total) checkable things in a week: topics, the build, the push.
    pub fn week_counts(&self, n: u32) -> (usize, usize) {
        let Some(w) = self.rm.week(n) else { return (0, 0) };
        let mut done = self.topics_done(n);
        let mut total = w.week.topic_count();
        if !w.week.build.is_empty() {
            total += 1;
            if self.st.builds.contains_key(&n) {
                done += 1;
            }
        }
        if w.week.ship {
            total += 1;
            if self.is_shipped(n) {
                done += 1;
            }
        }
        (done, total)
    }

    pub fn week_progress(&self, n: u32) -> f32 {
        let (done, total) = self.week_counts(n);
        if total == 0 {
            0.0
        } else {
            done as f32 / total as f32
        }
    }

    pub fn week_complete(&self, n: u32) -> bool {
        let (done, total) = self.week_counts(n);
        total > 0 && done == total
    }

    /// A week is "kept" for the streak when its output exists: the push if one
    /// is expected, otherwise the week's action.
    pub fn week_kept(&self, n: u32) -> bool {
        match self.rm.week(n) {
            Some(w) if w.week.ship => self.is_shipped(n),
            Some(_) => self.st.builds.contains_key(&n),
            None => false,
        }
    }

    pub fn overall_counts(&self) -> (usize, usize) {
        self.weeks.iter().fold((0, 0), |acc, w| {
            let (d, t) = self.week_counts(w.week.n);
            (acc.0 + d, acc.1 + t)
        })
    }

    pub fn overall_progress(&self) -> f32 {
        let (d, t) = self.overall_counts();
        if t == 0 {
            0.0
        } else {
            d as f32 / t as f32
        }
    }

    pub fn month_progress(&self, month: usize) -> f32 {
        let (d, t) = self.weeks.iter().filter(|w| w.month == month).fold((0, 0), |acc, w| {
            let (d, t) = self.week_counts(w.week.n);
            (acc.0 + d, acc.1 + t)
        });
        if t == 0 {
            0.0
        } else {
            d as f32 / t as f32
        }
    }

    pub fn weeks_complete(&self) -> usize {
        self.weeks.iter().filter(|w| self.week_complete(w.week.n)).count()
    }

    pub fn weeks_kept(&self) -> usize {
        self.weeks.iter().filter(|w| self.week_kept(w.week.n)).count()
    }

    pub fn status(&self, n: u32) -> WeekStatus {
        if self.week_complete(n) {
            return WeekStatus::Done;
        }
        let Some(slot) = self.slot_of_week(n) else { return WeekStatus::Upcoming };
        let elapsed = self.slots_elapsed();
        let current = matches!(self.phase(), Phase::Active { slot: s, .. } | Phase::Paused { next_slot: s } if s == slot);
        if current {
            WeekStatus::Current
        } else if slot < elapsed {
            WeekStatus::Behind
        } else {
            WeekStatus::Upcoming
        }
    }

    /// Weeks whose slot has passed without being completed.
    pub fn behind_weeks(&self) -> Vec<u32> {
        let elapsed = self.slots_elapsed();
        (0..elapsed.min(self.order.len()))
            .filter_map(|s| self.week_in_slot(s))
            .map(|w| w.week.n)
            .filter(|n| !self.week_complete(*n))
            .collect()
    }

    /// A week the roadmap allows skipping that is still ahead and can be
    /// pushed to the end. Only offered when behind.
    pub fn defer_suggestion(&self) -> Option<u32> {
        if self.behind_weeks().is_empty() {
            return None;
        }
        let elapsed = self.slots_elapsed();
        self.rm
            .fall_behind
            .skippable_weeks
            .iter()
            .copied()
            .find(|n| !self.st.deferred.contains(n) && !self.week_complete(*n) && self.slot_of_week(*n).is_some_and(|s| s >= elapsed))
    }

    pub fn can_defer(&self, n: u32) -> bool {
        self.rm.is_skippable(n) && !self.st.deferred.contains(&n) && !self.week_complete(n)
    }

    /// Consecutive kept weeks, counting back from the most recent slot. The
    /// current week counts once it is kept and never breaks the streak.
    pub fn streak(&self) -> usize {
        let elapsed = self.slots_elapsed().min(self.order.len());
        let mut streak = 0;
        for s in (0..elapsed).rev() {
            match self.week_in_slot(s) {
                Some(w) if self.week_kept(w.week.n) => streak += 1,
                _ => break,
            }
        }
        if let Phase::Active { slot, .. } = self.phase() {
            if self.week_in_slot(slot).is_some_and(|w| self.week_kept(w.week.n)) {
                streak += 1;
            }
        }
        streak
    }

    // ---- today ----

    pub fn routine_today(&self) -> Option<&'a Routine> {
        self.rm.routine_for(self.today.weekday().number_from_monday())
    }

    pub fn week_start(&self) -> NaiveDate {
        monday_of(self.today)
    }

    pub fn week_minutes(&self) -> u32 {
        let monday = self.week_start();
        self.st.minutes_between(monday, monday + Duration::days(6))
    }

    /// First unchecked topics of a week, as (key, text).
    pub fn next_topics(&self, n: u32, limit: usize) -> Vec<(String, String)> {
        let Some(w) = self.rm.week(n) else { return Vec::new() };
        let mut out = Vec::new();
        for (gi, g) in w.week.groups.iter().enumerate() {
            for (ii, item) in g.items.iter().enumerate() {
                let key = w.week.topic_key(gi, ii);
                if !self.st.topics.contains_key(&key) {
                    out.push((key, item.clone()));
                    if out.len() == limit {
                        return out;
                    }
                }
            }
        }
        out
    }
}

// ---- mutations that depend on the schedule ----

/// Records calendar weeks `since..cal` as off weeks of the given kind. The
/// current week (`cal`) is not included: it resumes the plan.
pub fn close_pause(st: &mut State, since: i64, cal: i64, kind: OffKind) {
    for c in since..cal {
        st.off_weeks.insert(c, kind);
    }
}

/// Turns exam mode on or off as of `today`.
pub fn set_exam_mode(rm: &Roadmap, st: &mut State, today: NaiveDate, on: bool) {
    let Some(cal) = Plan::new(rm, st, today).cal_index(today) else { return };
    let cal = cal.max(0);
    if on {
        if st.exam_since.is_none() {
            // A catch-up mark on the same week would hide the pause.
            st.off_weeks.remove(&cal);
            st.exam_since = Some(cal);
        }
    } else if let Some(since) = st.exam_since.take() {
        // Weeks fully spent in exam mode stay recorded; the current week resumes.
        close_pause(st, since, cal, OffKind::Exam);
    }
}

/// Gives the current plan week one more calendar week. Returns false if
/// that is not possible right now.
pub fn add_catchup_week(rm: &Roadmap, st: &mut State, today: NaiveDate) -> bool {
    let plan = Plan::new(rm, st, today);
    let (Some(cal), Phase::Active { extended: false, .. }) = (plan.cal_index(today), plan.phase()) else { return false };
    st.off_weeks.insert(cal, OffKind::Catchup);
    true
}

pub fn remove_catchup_week(rm: &Roadmap, st: &mut State, today: NaiveDate) -> bool {
    let plan = Plan::new(rm, st, today);
    let Some(cal) = plan.cal_index(today) else { return false };
    if st.off_weeks.get(&cal) == Some(&OffKind::Catchup) {
        st.off_weeks.remove(&cal);
        true
    } else {
        false
    }
}

pub fn defer_week(rm: &Roadmap, st: &mut State, n: u32) -> bool {
    if rm.is_skippable(n) && !st.deferred.contains(&n) {
        st.deferred.push(n);
        true
    } else {
        false
    }
}

pub fn undefer_week(st: &mut State, n: u32) {
    st.deferred.retain(|x| *x != n);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Ship;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn setup() -> (Roadmap, State) {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 11, 9)); // a Monday
        (rm, st)
    }

    fn complete_week(rm: &Roadmap, st: &mut State, n: u32) {
        let w = rm.week(n).unwrap();
        for k in w.week.topic_keys() {
            st.topics.insert(k, d(2026, 11, 9));
        }
        st.builds.insert(n, d(2026, 11, 9));
        if w.week.ship {
            st.ships.insert(n, Ship { url: "https://github.com/me/repo".into(), date: None });
        }
    }

    #[test]
    fn monday_helper() {
        assert_eq!(monday_of(d(2026, 11, 12)), d(2026, 11, 9));
        assert_eq!(monday_of(d(2026, 11, 9)), d(2026, 11, 9));
        assert_eq!(monday_of(d(2026, 11, 15)), d(2026, 11, 9));
    }

    #[test]
    fn phases_over_a_plain_run() {
        let (rm, mut st) = setup();
        st.start = None;
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 12)).phase(), Phase::NotStarted);
        st.start = Some(d(2026, 11, 9));
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 6)).phase(), Phase::Before { days: 3 });
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 9)).phase(), Phase::Active { slot: 0, extended: false });
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 15)).phase(), Phase::Active { slot: 0, extended: false });
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 16)).phase(), Phase::Active { slot: 1, extended: false });
        // Week 12 ends on Sunday 31 Jan 2027.
        let p = Plan::new(&rm, &st, d(2027, 1, 31));
        assert_eq!(p.phase(), Phase::Active { slot: 11, extended: false });
        assert_eq!(p.finish_date(), Some(d(2027, 1, 31)));
        assert_eq!(Plan::new(&rm, &st, d(2027, 2, 1)).phase(), Phase::Finished);
    }

    #[test]
    fn week_dates_without_interruptions() {
        let (rm, st) = setup();
        let p = Plan::new(&rm, &st, d(2026, 11, 12));
        assert_eq!(p.week_dates(1), Some((d(2026, 11, 9), d(2026, 11, 15))));
        assert_eq!(p.week_dates(3), Some((d(2026, 11, 23), d(2026, 11, 29))));
        assert_eq!(p.focus_week().unwrap().week.n, 1);
    }

    #[test]
    fn exam_mode_pauses_and_shifts_later_weeks() {
        let (rm, mut st) = setup();
        // Exams start in calendar week 2 (23 Nov), last two weeks.
        set_exam_mode(&rm, &mut st, d(2026, 11, 24), true);
        let p = Plan::new(&rm, &st, d(2026, 11, 25));
        assert_eq!(p.phase(), Phase::Paused { next_slot: 2 });
        assert_eq!(p.focus_week().unwrap().week.n, 3);
        // Still paused a week later, without any other change.
        assert_eq!(Plan::new(&rm, &st, d(2026, 12, 2)).phase(), Phase::Paused { next_slot: 2 });
        // Back on Monday 7 Dec: week 3 runs then.
        set_exam_mode(&rm, &mut st, d(2026, 12, 7), false);
        let p = Plan::new(&rm, &st, d(2026, 12, 7));
        assert_eq!(p.phase(), Phase::Active { slot: 2, extended: false });
        assert_eq!(p.week_dates(3), Some((d(2026, 12, 7), d(2026, 12, 13))));
        assert_eq!(p.week_dates(2), Some((d(2026, 11, 16), d(2026, 11, 22))));
        // Two exam weeks push the finish out by two weeks.
        assert_eq!(p.finish_date(), Some(d(2027, 2, 14)));
        assert_eq!(st.off_weeks.len(), 2);
    }

    #[test]
    fn exam_mode_toggled_within_one_week_changes_nothing() {
        let (rm, mut st) = setup();
        set_exam_mode(&rm, &mut st, d(2026, 11, 17), true);
        assert!(matches!(Plan::new(&rm, &st, d(2026, 11, 17)).phase(), Phase::Paused { next_slot: 1 }));
        set_exam_mode(&rm, &mut st, d(2026, 11, 19), false);
        assert!(st.off_weeks.is_empty());
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 19)).phase(), Phase::Active { slot: 1, extended: false });
    }

    #[test]
    fn open_exam_mode_projects_resume_next_week() {
        let (rm, mut st) = setup();
        set_exam_mode(&rm, &mut st, d(2026, 11, 17), true);
        let p = Plan::new(&rm, &st, d(2026, 11, 18));
        // Week 2 is expected to run the week after the current one.
        assert_eq!(p.week_dates(2), Some((d(2026, 11, 23), d(2026, 11, 29))));
        assert_eq!(p.finish_date(), Some(d(2027, 2, 7)));
    }

    #[test]
    fn catchup_week_extends_the_current_week() {
        let (rm, mut st) = setup();
        let today = d(2026, 11, 18); // plan week 2
        assert!(add_catchup_week(&rm, &mut st, today));
        let p = Plan::new(&rm, &st, today);
        assert_eq!(p.phase(), Phase::Active { slot: 1, extended: true });
        assert_eq!(p.week_dates(2), Some((d(2026, 11, 16), d(2026, 11, 29))));
        assert_eq!(p.week_dates(3), Some((d(2026, 11, 30), d(2026, 12, 6))));
        // Cannot stack a second one on the same calendar week.
        assert!(!add_catchup_week(&rm, &mut st, today));
        // The following week is still plan week 2, now as its normal week.
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 24)).phase(), Phase::Active { slot: 1, extended: false });
        assert!(remove_catchup_week(&rm, &mut st, today));
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 24)).phase(), Phase::Active { slot: 2, extended: false });
    }

    #[test]
    fn deferring_week_8_moves_it_to_the_end() {
        let (rm, mut st) = setup();
        assert!(!defer_week(&rm, &mut st, 6), "critical weeks cannot be deferred");
        assert!(defer_week(&rm, &mut st, 8));
        assert!(!defer_week(&rm, &mut st, 8));
        let p = Plan::new(&rm, &st, d(2026, 11, 12));
        assert_eq!(p.slot_of_week(9), Some(7));
        assert_eq!(p.slot_of_week(12), Some(10));
        assert_eq!(p.slot_of_week(8), Some(11));
        assert_eq!(p.slot_count(), 12);
        // Week 9 now runs where week 8 would have.
        assert_eq!(p.week_dates(9), Some((d(2026, 12, 28), d(2027, 1, 3))));
        undefer_week(&mut st, 8);
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 12)).slot_of_week(8), Some(7));
    }

    #[test]
    fn progress_counts_topics_build_and_push() {
        let (rm, mut st) = setup();
        let today = d(2026, 11, 12);
        // Week 1: 12 topics + build + push.
        assert_eq!(Plan::new(&rm, &st, today).week_counts(1), (0, 14));
        st.topics.insert("w1.g0.i0".into(), today);
        st.builds.insert(1, today);
        assert_eq!(Plan::new(&rm, &st, today).week_counts(1), (2, 14));
        // A blank URL is not a push.
        st.ships.insert(1, Ship { url: "  ".into(), date: None });
        assert!(!Plan::new(&rm, &st, today).is_shipped(1));
        complete_week(&rm, &mut st, 1);
        let p = Plan::new(&rm, &st, today);
        assert!(p.week_complete(1));
        assert_eq!(p.status(1), WeekStatus::Done);
        assert_eq!(p.status(2), WeekStatus::Upcoming);
        // Week 12 has no push requirement: 9 topics + action.
        assert_eq!(p.week_counts(12), (0, 10));
        assert!(p.overall_progress() > 0.0 && p.overall_progress() < 0.2);
        assert_eq!(p.weeks_complete(), 1);
    }

    #[test]
    fn behind_detection_and_defer_suggestion() {
        let (rm, mut st) = setup();
        // In plan week 3 with weeks 1 and 2 untouched.
        let today = d(2026, 11, 25);
        let p = Plan::new(&rm, &st, today);
        assert_eq!(p.behind_weeks(), vec![1, 2]);
        assert_eq!(p.status(1), WeekStatus::Behind);
        assert_eq!(p.status(3), WeekStatus::Current);
        assert_eq!(p.defer_suggestion(), Some(8));
        complete_week(&rm, &mut st, 1);
        complete_week(&rm, &mut st, 2);
        let p = Plan::new(&rm, &st, today);
        assert!(p.behind_weeks().is_empty());
        assert_eq!(p.defer_suggestion(), None, "no suggestion when on track");
    }

    #[test]
    fn defer_is_not_suggested_once_week_8_has_passed() {
        let (rm, st) = setup();
        // Plan week 10: week 8's slot is in the past.
        let p = Plan::new(&rm, &st, d(2027, 1, 13));
        assert!(!p.behind_weeks().is_empty());
        assert_eq!(p.defer_suggestion(), None);
    }

    #[test]
    fn streak_counts_kept_weeks_and_ignores_the_unfinished_current_one() {
        let (rm, mut st) = setup();
        let today = d(2026, 11, 30); // plan week 4
        assert_eq!(Plan::new(&rm, &st, today).streak(), 0);
        for n in [2, 3] {
            st.ships.insert(n, Ship { url: "https://github.com/me/r".into(), date: None });
        }
        // Week 1 missed, weeks 2 and 3 pushed, week 4 in progress.
        assert_eq!(Plan::new(&rm, &st, today).streak(), 2);
        st.ships.insert(4, Ship { url: "https://github.com/me/r".into(), date: None });
        assert_eq!(Plan::new(&rm, &st, today).streak(), 3);
        // Missing week 3 breaks it.
        st.ships.remove(&3);
        assert_eq!(Plan::new(&rm, &st, today).streak(), 1);
    }

    #[test]
    fn exam_weeks_do_not_break_the_streak() {
        let (rm, mut st) = setup();
        st.ships.insert(1, Ship { url: "https://github.com/me/r".into(), date: None });
        set_exam_mode(&rm, &mut st, d(2026, 11, 16), true);
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 26)).streak(), 1);
        set_exam_mode(&rm, &mut st, d(2026, 11, 30), false);
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 30)).streak(), 1);
    }

    #[test]
    fn today_helpers() {
        let (rm, mut st) = setup();
        let thu = d(2026, 11, 12);
        st.add_minutes(d(2026, 11, 9), 120);
        st.add_minutes(thu, 45);
        st.add_minutes(d(2026, 11, 16), 60); // next week
        let p = Plan::new(&rm, &st, thu);
        assert_eq!(p.routine_today().unwrap().kind, "learn");
        assert_eq!(p.week_minutes(), 165);
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 13)).routine_today().unwrap().kind, "rest");
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 15)).routine_today().unwrap().kind, "polish");
        let next = p.next_topics(1, 3);
        assert_eq!(next.len(), 3);
        assert_eq!(next[0].0, "w1.g0.i0");
    }

    #[test]
    fn paused_weeks_use_no_slots_and_keep_the_streak() {
        let (rm, mut st) = setup();
        st.ships.insert(1, Ship { url: "https://github.com/me/r".into(), date: None });
        // Plan week 2 runs in calendar week 1; the roadmap is set aside for four weeks.
        close_pause(&mut st, 1, 5, OffKind::Paused);
        assert_eq!(st.off_weeks.len(), 4);
        assert_eq!(Plan::new(&rm, &st, d(2026, 11, 25)).phase(), Phase::Paused { next_slot: 1 });
        let p = Plan::new(&rm, &st, d(2026, 12, 14)); // calendar week 5
        assert_eq!(p.phase(), Phase::Active { slot: 1, extended: false });
        assert_eq!(p.streak(), 1);
        assert_eq!(p.week_dates(2), Some((d(2026, 12, 14), d(2026, 12, 20))));
        // An empty range records nothing.
        let before = st.off_weeks.len();
        close_pause(&mut st, 5, 5, OffKind::Paused);
        assert_eq!(st.off_weeks.len(), before);
    }
}
