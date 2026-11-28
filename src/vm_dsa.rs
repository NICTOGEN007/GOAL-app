//! Turns the DSA log and the problem sheets into what the DSA screens show.

use chrono::NaiveDate;
use slint::SharedString;

use crate::dsa::{Progress, View};
use crate::plan::Plan;
use crate::{DsaRow, DsaSheetChip, DsaVM, HeatCell};

fn s(text: impl AsRef<str>) -> SharedString {
    SharedString::from(text.as_ref())
}

/// "just now", "5 min ago", "3 h ago", "2 days ago".
pub fn fmt_ago(secs: i64) -> String {
    match secs.max(0) {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86399 => format!("{} h ago", secs / 3600),
        _ => {
            let days = secs / 86400;
            if days == 1 {
                "1 day ago".to_string()
            } else {
                format!("{days} days ago")
            }
        }
    }
}

/// What the DSA screens need to know that is not in the log: the login and the clock.
pub struct Connection {
    pub has_session: bool,
    pub syncing: bool,
    pub now: i64,
}

fn status_line(view: &View, conn: &Connection) -> (String, bool) {
    let lc = &view.state.leetcode;
    if conn.syncing {
        ("Syncing...".to_string(), false)
    } else if !lc.last_error.is_empty() {
        (lc.last_error.clone(), true)
    } else if lc.partial {
        (crate::leetcode::MSG_LOGIN_AGAIN.to_string(), true)
    } else if lc.last_sync > 0 {
        (format!("Synced {}", fmt_ago(conn.now - lc.last_sync)), false)
    } else if conn.has_session {
        ("Not synced yet".to_string(), false)
    } else {
        (String::new(), false)
    }
}

/// The icon and colour a pattern gets in the UI: (icon index, colour index 0 to 5).
/// Icons: 0 puzzle (any other), 1 array, 2 hash, 3 two pointers, 4 window, 5 stack,
/// 6 queue, 7 search, 8 linked list, 9 tree, 10 text (trie, strings), 11 heap,
/// 12 backtracking, 13 graph, 14 grid (DP, matrix), 15 greedy, 16 intervals,
/// 17 maths, 18 bits, 19 code.
pub fn pattern_style(title: &str) -> (i32, i32) {
    let t = title.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    let icon = if has(&["two pointer"]) {
        3
    } else if has(&["sliding window"]) {
        4
    } else if has(&["tree", "bst"]) {
        9
    } else if has(&["binary search"]) {
        7
    } else if has(&["linked list"]) {
        8
    } else if has(&["trie", "string"]) && !has(&["array"]) {
        10
    } else if has(&["heap", "priority"]) {
        11
    } else if has(&["backtrack", "recursion"]) {
        12
    } else if has(&["graph"]) {
        13
    } else if has(&["dynamic", "dp", "matrix"]) {
        14
    } else if has(&["greedy", "kadane"]) {
        15
    } else if has(&["interval"]) {
        16
    } else if has(&["math"]) {
        17
    } else if has(&["bit"]) {
        18
    } else if has(&["stack"]) {
        5
    } else if has(&["queue"]) {
        6
    } else if has(&["hash", "map / set"]) {
        2
    } else if has(&["array", "prefix"]) {
        1
    } else if has(&["javascript", "week"]) {
        19
    } else {
        0
    };
    (icon, (icon * 5) % 6)
}

fn counts(p: &Progress) -> (i32, i32, i32, i32, i32, i32) {
    (p.easy.done as i32, p.easy.total as i32, p.medium.done as i32, p.medium.total as i32, p.hard.done as i32, p.hard.total as i32)
}

pub fn dsa_vm(view: &View, plan: &Plan, conn: &Connection) -> DsaVM {
    let (catalog, state) = (view.catalog, view.state);
    let sheet = view.active_sheet();
    let p = state.sheet_progress(catalog, sheet);
    let (easy_done, easy_total, medium_done, medium_total, hard_done, hard_total) = counts(&p);
    let (split, other) = state.solved_split(catalog);
    let lc = &state.leetcode;
    let (lc_status, lc_warning) = status_line(view, conn);

    // The next problem: from this week's patterns if there are any, otherwise from anywhere in the sheet.
    let patterns = plan.focus_week().map(|w| w.week.dsa.clone()).unwrap_or_default();
    let next = state
        .next_unsolved(catalog, sheet, &patterns, 1)
        .first()
        .copied()
        .or_else(|| state.next_unsolved(catalog, sheet, &[], 1).first().copied());
    let mut vm = DsaVM {
        sheet_id: s(&sheet.id),
        sheet_title: s(&sheet.title),
        sheet_source: s(&sheet.source),
        done: p.all.done as i32,
        total: p.all.total as i32,
        progress: p.all.fraction(),
        easy_done,
        easy_total,
        medium_done,
        medium_total,
        hard_done,
        hard_total,
        streak: state.daily_streak(plan.today) as i32,
        today: state.solved_on(plan.today) as i32,
        solved_total: state.solved.len() as i32,
        solved_easy: split.easy as i32,
        solved_medium: split.medium as i32,
        solved_hard: split.hard as i32,
        solved_other: other as i32,
        since_label: s(format!("Fresh start {}", state.baseline.format("%-d %b"))),
        lc_connected: conn.has_session,
        lc_user: s(&lc.username),
        lc_status: s(lc_status),
        lc_warning,
        lc_syncing: conn.syncing,
        lc_lifetime: s(if lc.lifetime.all() > 0 {
            format!("LeetCode total {} ({} easy, {} medium, {} hard)", lc.lifetime.all(), lc.lifetime.easy, lc.lifetime.medium, lc.lifetime.hard)
        } else {
            String::new()
        }),
        ..Default::default()
    };
    if let Some(slug) = next {
        if let Some(problem) = catalog.problem(slug) {
            vm.next_slug = s(slug);
            vm.next_title = s(&problem.title);
            vm.next_difficulty = problem.difficulty.code();
            let pattern = problem.pattern.as_deref().unwrap_or("");
            vm.next_pattern = s(pattern);
            (vm.next_icon, vm.next_tone) = pattern_style(pattern);
            vm.next_url = s(problem.link(slug));
            vm.next_video = s(problem.video_link());
        }
    }
    vm
}

pub fn sheet_chips(view: &View) -> Vec<DsaSheetChip> {
    let active = view.active_sheet();
    view.catalog
        .sheets
        .iter()
        .map(|sheet| {
            let p = view.state.sheet_progress(view.catalog, sheet);
            DsaSheetChip {
                id: s(&sheet.id),
                title: s(&sheet.title),
                short: s(&sheet.short),
                done: p.all.done as i32,
                total: p.all.total as i32,
                active: sheet.id == active.id,
            }
        })
        .collect()
}

/// The open sections of the active sheet as one flat list.
pub fn rows(view: &View) -> Vec<DsaRow> {
    let sheet = view.active_sheet();
    let mut out = Vec::new();
    for (i, section) in sheet.sections.iter().enumerate() {
        let key = format!("{}/{}", sheet.id, i);
        let open = view.state.open_sections.contains(&key);
        let p = view.state.section_progress(view.catalog, section);
        let (icon, tone) = pattern_style(&section.title);
        out.push(DsaRow {
            header: true,
            icon,
            tone,
            title: s(&section.title),
            done: p.all.done as i32,
            total: p.all.total as i32,
            open,
            key: s(key),
            ..Default::default()
        });
        if !open {
            continue;
        }
        for slug in &section.problems {
            let Some(problem) = view.catalog.problem(slug) else { continue };
            let solve = view.state.solved.get(slug);
            out.push(DsaRow {
                header: false,
                key: s(slug),
                title: s(&problem.title),
                difficulty: problem.difficulty.code(),
                solved: solve.is_some(),
                synced: solve.is_some_and(|x| x.source == crate::dsa::Source::Sync),
                manual_only: !problem.on_leetcode(),
                premium: problem.premium,
                pattern: s(problem.pattern.as_deref().unwrap_or("")),
                url: s(problem.link(slug)),
                video: s(problem.video_link()),
                ..Default::default()
            });
        }
    }
    out
}

pub fn heat(view: &View, today: NaiveDate, weeks: usize) -> Vec<HeatCell> {
    view.state
        .heatmap(today, weeks)
        .into_iter()
        .map(|d| HeatCell { count: d.count as i32, today: d.date == today, future: d.future })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsa::{Catalog, DsaState};
    use crate::roadmap::{Roadmap, INTERNSHIP_ROADMAP};
    use crate::state::State;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn plan_state() -> (Roadmap, State) {
        let rm = Roadmap::parse(INTERNSHIP_ROADMAP).unwrap();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 11, 30));
        (rm, st)
    }

    const CONN: Connection = Connection { has_session: false, syncing: false, now: 1_800_000_000 };

    #[test]
    fn ago_text() {
        assert_eq!(fmt_ago(5), "just now");
        assert_eq!(fmt_ago(120), "2 min ago");
        assert_eq!(fmt_ago(7300), "2 h ago");
        assert_eq!(fmt_ago(86400), "1 day ago");
        assert_eq!(fmt_ago(3 * 86400 + 5), "3 days ago");
        assert_eq!(fmt_ago(-30), "just now");
    }

    #[test]
    fn a_fresh_log_shows_zeros_and_the_first_problem_to_do() {
        let (rm, st) = plan_state();
        let log = DsaState::new(d(2026, 11, 28));
        let plan = Plan::new(&rm, &st, d(2026, 12, 1)); // week 1: Arrays & Hashing
        let view = View::new(&log, Catalog::bundled());
        let vm = dsa_vm(&view, &plan, &CONN);
        assert_eq!((vm.sheet_id.as_str(), vm.done, vm.total), ("neetcode150", 0, 150));
        assert_eq!((vm.streak, vm.today, vm.solved_total), (0, 0, 0));
        assert_eq!(vm.since_label, "Fresh start 28 Nov");
        assert_eq!(vm.easy_total + vm.medium_total + vm.hard_total, 150);
        assert_eq!(vm.next_slug, "contains-duplicate");
        assert_eq!(vm.next_title, "Contains Duplicate");
        assert_eq!(vm.next_difficulty, 0);
        assert_eq!(vm.next_url, "https://leetcode.com/problems/contains-duplicate/");
        assert!(vm.next_video.starts_with("https://www.youtube.com/watch?v="));
        assert!(!vm.lc_connected && vm.lc_status.is_empty() && vm.lc_lifetime.is_empty());
    }

    #[test]
    fn the_next_problem_follows_the_weeks_patterns() {
        let (rm, st) = plan_state();
        let log = DsaState::new(d(2026, 11, 28));
        // Week 3 is Stack, Binary Search, Linked List.
        let plan = Plan::new(&rm, &st, d(2026, 12, 15));
        let view = View::new(&log, Catalog::bundled());
        let vm = dsa_vm(&view, &plan, &CONN);
        assert!(["Stack", "Binary Search", "Linked List"].contains(&vm.next_pattern.as_str()), "got {}", vm.next_pattern);
        // A week with no patterns (or none unsolved) falls back to the sheet's order.
        let plan = Plan::new(&rm, &st, d(2027, 2, 17));
        assert_eq!(dsa_vm(&view, &plan, &CONN).next_slug, "contains-duplicate");
    }

    #[test]
    fn leetcode_status_lines() {
        let (rm, st) = plan_state();
        let plan = Plan::new(&rm, &st, d(2026, 12, 1));
        let mut log = DsaState::new(d(2026, 11, 28));
        let line = |log: &DsaState, conn: &Connection| {
            let vm = dsa_vm(&View::new(log, Catalog::bundled()), &plan, conn);
            (vm.lc_status.to_string(), vm.lc_warning)
        };
        let signed_in = Connection { has_session: true, ..CONN };
        assert_eq!(line(&log, &signed_in), ("Not synced yet".to_string(), false));
        log.leetcode.last_sync = CONN.now - 180;
        log.leetcode.username = "sample-user".into();
        log.leetcode.lifetime = crate::dsa::Totals { easy: 30, medium: 25, hard: 6 };
        assert_eq!(line(&log, &signed_in), ("Synced 3 min ago".to_string(), false));
        let vm = dsa_vm(&View::new(&log, Catalog::bundled()), &plan, &signed_in);
        assert_eq!(vm.lc_lifetime, "LeetCode total 61 (30 easy, 25 medium, 6 hard)");
        assert_eq!(vm.lc_user, "sample-user");
        assert!(vm.lc_connected);
        log.leetcode.partial = true;
        assert_eq!(line(&log, &signed_in), ("Log in again for a full sync".to_string(), true));
        log.leetcode.last_error = "Could not reach LeetCode. Check the connection.".into();
        assert_eq!(line(&log, &signed_in), ("Could not reach LeetCode. Check the connection.".to_string(), true));
        assert_eq!(line(&log, &Connection { syncing: true, ..signed_in }).0, "Syncing...");
    }

    #[test]
    fn rows_list_open_sections_only() {
        let mut log = DsaState::new(d(2026, 11, 28));
        log.toggle_manual("contains-duplicate", d(2026, 11, 28));
        log.merge_sync([("valid-anagram".to_string(), d(2026, 11, 29), String::new())]);
        let c = Catalog::bundled();
        let view = View::new(&log, c);
        let closed = rows(&view);
        let sheet = c.sheet("neetcode150").unwrap();
        assert_eq!(closed.len(), sheet.sections.len());
        assert!(closed.iter().all(|r| r.header && !r.open));
        assert_eq!((closed[0].done, closed[0].total), (2, 9));
        assert_eq!(closed[0].key, "neetcode150/0");

        log.toggle_section("neetcode150/0");
        let view = View::new(&log, c);
        let open = rows(&view);
        assert_eq!(open.len(), sheet.sections.len() + 9);
        assert!(open[0].open);
        let first = &open[1];
        assert_eq!((first.key.as_str(), first.title.as_str(), first.solved, first.synced), ("contains-duplicate", "Contains Duplicate", true, false));
        assert!(open[2].solved && open[2].synced, "valid-anagram came from a sync");
        assert!(!open[3].solved);
        assert!(open[1..10].iter().all(|r| !r.header && !r.manual_only));
        // Sections can be closed again.
        log.toggle_section("neetcode150/0");
        assert_eq!(rows(&View::new(&log, c)).len(), sheet.sections.len());
    }

    #[test]
    fn problems_outside_leetcode_are_marked_hand_only() {
        let mut log = DsaState::new(d(2026, 11, 28));
        log.active_sheet = "striver-sde".into();
        let c = Catalog::bundled();
        let sheet = c.sheet("striver-sde").unwrap();
        for i in 0..sheet.sections.len() {
            log.toggle_section(&format!("striver-sde/{i}"));
        }
        let list = rows(&View::new(&log, c));
        assert_eq!(list.iter().filter(|r| !r.header).count(), 179);
        let manual: Vec<&DsaRow> = list.iter().filter(|r| r.manual_only).collect();
        assert_eq!(manual.len(), 35);
        assert!(manual.iter().all(|r| r.key.starts_with("tuf:") && r.url.starts_with("https://")));
        let chips = sheet_chips(&View::new(&log, c));
        assert_eq!(chips.len(), 7);
        assert_eq!(chips.iter().filter(|c| c.active).count(), 1);
        assert!(chips.iter().find(|c| c.id == "striver-sde").unwrap().active);
        assert_eq!(chips.iter().map(|c| c.total).collect::<Vec<_>>(), [150, 75, 450, 75, 75, 150, 179]);
    }

    #[test]
    fn every_pattern_gets_an_icon_and_a_colour() {
        assert_eq!(pattern_style("Two Pointers").0, 3);
        assert_eq!(pattern_style("Sliding Window").0, 4);
        assert_eq!(pattern_style("Arrays & Hashing").0, 2);
        assert_eq!(pattern_style("Array / String").0, 1);
        assert_eq!(pattern_style("Binary Tree - DFS").0, 9);
        assert_eq!(pattern_style("Heap / Priority Queue").0, 11);
        assert_eq!(pattern_style("1-D Dynamic Programming").0, 14);
        assert_eq!(pattern_style("Stack and Queues").0, 5);
        assert_eq!(pattern_style("Something new").0, 0);
        let c = Catalog::bundled();
        for sheet in &c.sheets {
            for section in &sheet.sections {
                let (icon, tone) = pattern_style(&section.title);
                assert!((0..=19).contains(&icon) && (0..6).contains(&tone), "{}", section.title);
            }
        }
        // Neighbouring NeetCode patterns do not share a colour unless they share an icon too.
        let nc = c.sheet("neetcode150").unwrap();
        let styles: Vec<(i32, i32)> = nc.sections.iter().map(|s| pattern_style(&s.title)).collect();
        assert!(styles.windows(2).all(|w| w[0].1 != w[1].1 || w[0].0 == w[1].0), "{styles:?}");
    }

    #[test]
    fn heat_cells_mark_today_and_the_future() {
        let mut log = DsaState::new(d(2026, 11, 1));
        log.toggle_manual("a", d(2026, 11, 26));
        let cells = heat(&View::new(&log, Catalog::bundled()), d(2026, 11, 26), 16);
        assert_eq!(cells.len(), 112);
        assert_eq!(cells.iter().filter(|c| c.today).count(), 1);
        assert_eq!(cells.iter().filter(|c| c.future).count(), 3);
        assert_eq!(cells.iter().map(|c| c.count).sum::<i32>(), 1);
    }
}
