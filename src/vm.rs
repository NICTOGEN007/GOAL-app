//! Turns roadmap + state into the plain structs the UI shows, and into the
//! schedule file read by the Android reminder and home-screen widget.

use chrono::{Datelike, Duration, NaiveDate};
use serde_json::json;
use slint::SharedString;

use crate::dsa::View as DsaView;
use crate::github::RepoPush;
use crate::plan::{Phase, Plan, WeekStatus};
use crate::roadmap::Roadmap;
use crate::state::State;
use crate::{
    CheckRow, CourseRow, DayBar, ExplainRow, GoalRow, LinkRow, MinorCard, MonthCard, OutreachRow, OutreachVM, ProjectCard, RepoHit,
    RoadmapRow, SettingsVM, ShipDot, StartOption, StatsVM, TodayVM, TopicRow, WeekCard, WeekDetail,
};

fn s(text: impl AsRef<str>) -> SharedString {
    SharedString::from(text.as_ref())
}

pub fn fmt_day(d: NaiveDate) -> String {
    d.format("%a %-d %b").to_string()
}

pub fn fmt_short(d: NaiveDate) -> String {
    d.format("%-d %b").to_string()
}

pub fn fmt_long(d: NaiveDate) -> String {
    d.format("%a %-d %b %Y").to_string()
}

pub fn fmt_range(a: NaiveDate, b: NaiveDate) -> String {
    if a.month() == b.month() && a.year() == b.year() {
        format!("{}–{}", a.day(), b.format("%-d %b"))
    } else {
        format!("{} – {}", a.format("%-d %b"), b.format("%-d %b"))
    }
}

/// Hours with at most one decimal: 90 min -> "1.5", 120 min -> "2".
pub fn fmt_hours(minutes: u32) -> String {
    let tenths = (minutes as f32 / 6.0).round() as u32;
    if tenths % 10 == 0 {
        format!("{}", tenths / 10)
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

pub fn fmt_minutes(minutes: u32) -> String {
    if minutes < 60 {
        format!("{minutes} min")
    } else if minutes % 60 == 0 {
        format!("{} h", minutes / 60)
    } else {
        format!("{} h {} min", minutes / 60, minutes % 60)
    }
}

pub fn fmt_clock(hour: u32, minute: u32) -> String {
    let (h12, suffix) = match hour {
        0 => (12, "am"),
        1..=11 => (hour, "am"),
        12 => (12, "pm"),
        _ => (hour - 12, "pm"),
    };
    format!("{h12}:{minute:02} {suffix}")
}

/// First letter upper case: "messages" -> "Messages".
pub fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// First letter lower case: "The goal" -> "the goal".
pub fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn kind_code(kind: &str) -> i32 {
    match kind {
        "rest" => 1,
        "build" => 2,
        "polish" => 3,
        _ => 0,
    }
}

fn status_code(st: WeekStatus) -> i32 {
    match st {
        WeekStatus::Upcoming => 0,
        WeekStatus::Current => 1,
        WeekStatus::Done => 2,
        WeekStatus::Behind => 3,
    }
}

fn project_label(rm: &Roadmap, id: &Option<String>) -> String {
    id.as_ref()
        .and_then(|id| rm.projects.iter().position(|p| &p.id == id))
        .map(|i| format!("Project {}", i + 1))
        .unwrap_or_default()
}

fn host_of(url: &str) -> String {
    url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").split('/').next().unwrap_or("").to_string()
}

fn list_weeks(ns: &[u32]) -> String {
    match ns {
        [] => String::new(),
        [a] => format!("Week {a} is not finished."),
        [a, b] => format!("Weeks {a} and {b} are not finished."),
        _ => {
            let head: Vec<String> = ns[..ns.len() - 1].iter().map(|n| n.to_string()).collect();
            format!("Weeks {} and {} are not finished.", head.join(", "), ns[ns.len() - 1])
        }
    }
}

/// What a given day asks for: (kind, small label, title, detail).
fn mission(plan: &Plan, n: u32) -> (i32, String, String, String) {
    let Some(w) = plan.rm.week(n) else { return (0, String::new(), String::new(), String::new()) };
    let Some(r) = plan.routine_today() else {
        return (0, "THIS WEEK".into(), w.week.title.clone(), w.week.build.clone());
    };
    let label = format!("{} · {}", r.title.to_uppercase(), r.label.to_uppercase());
    let open_topics = w.week.topic_count() - plan.topics_done(n);
    let next = plan.next_topics(n, 1).into_iter().next().map(|t| t.1);
    let built = plan.st.builds.contains_key(&n);
    let (title, detail) = match r.kind.as_str() {
        "rest" => {
            if open_topics > 0 {
                ("Rest, or catch up".to_string(), format!("{} still open this week. Close a couple, or take the day off.", plural(open_topics, "topic is", "topics are")))
            } else {
                ("Rest day".to_string(), "Nothing owed this week so far. Take the day off.".to_string())
            }
        }
        "build" => {
            if built {
                ("Build is done".to_string(), "Use the time to polish, or get ahead on next week.".to_string())
            } else {
                ("Build day".to_string(), w.week.build.clone())
            }
        }
        "polish" => {
            let mut detail = r.detail.clone();
            if w.week.ship && !plan.is_shipped(n) {
                detail.push_str(". Then log the repo link here.");
            } else {
                detail.push('.');
            }
            if plan.rm.outreach.target > 0 && (w.month as u32 + 1) >= plan.rm.outreach.from_month {
                detail.push_str(&format!(" Send this week's {} too.", plan.rm.outreach.weekly_noun()));
            }
            ("Polish and push".to_string(), detail)
        }
        _ => match next {
            Some(topic) => (topic, format!("{}.", r.detail)),
            None => ("All topics covered".to_string(), "Get a head start on the build.".to_string()),
        },
    };
    (kind_code(&r.kind), label, title, detail)
}

/// "Good morning", "Good afternoon" or "Good evening" for an hour of the day (0 to 23).
pub fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

/// "Arrays & Hashing, Two Pointers", or "any problem" for a goal that counts every solve.
pub fn dsa_patterns_text(patterns: &[String]) -> String {
    if patterns.is_empty() {
        "any problem".to_string()
    } else {
        patterns.join(", ")
    }
}

pub fn today(plan: &Plan, hits: &[RepoPush], dsa: &DsaView) -> TodayVM {
    let rm = plan.rm;
    let st = plan.st;
    let phase = plan.phase();
    let focus = plan.focus_week();
    let mut vm = TodayVM {
        phase: match phase {
            Phase::NotStarted => 0,
            Phase::Before { .. } => 1,
            Phase::Active { .. } => 2,
            Phase::Paused { .. } => 3,
            Phase::Finished => 4,
        },
        date_label: s(plan.today.format("%A %-d %B").to_string().to_uppercase()),
        week_count: plan.slot_count() as i32,
        overall_progress: plan.overall_progress(),
        budget_min: rm.budget.min_hours,
        budget_max: rm.budget.max_hours,
        hours_week: plan.week_minutes() as f32 / 60.0,
        hours_today: (st.minutes_on(plan.today) as f32 / 6.0).round() / 10.0,
        hours_label: s(fmt_hours(plan.week_minutes())),
        streak: plan.streak() as i32,
        month_n: 1,
        due_hint: s(due_hint(st, plan.today)),
        dsa_streak: dsa.state.daily_streak(plan.today) as i32,
        dsa_today: dsa.state.solved_on(plan.today) as i32,
        ..Default::default()
    };

    if let Some(w) = focus {
        let n = w.week.n;
        let (done, total) = plan.week_counts(n);
        vm.week_n = n as i32;
        vm.month_n = w.month as i32 + 1;
        vm.week_title = s(&w.week.title);
        vm.month_title = s(&rm.months[w.month].title);
        vm.week_dates = s(plan.week_dates(n).map(|(a, b)| fmt_range(a, b)).unwrap_or_default());
        vm.week_progress = plan.week_progress(n);
        vm.week_done = done as i32;
        vm.week_total = total as i32;
        vm.topics_done = plan.topics_done(n) as i32;
        vm.topics_total = w.week.topic_count() as i32;
        vm.build_done = st.builds.contains_key(&n);
        vm.shipped = plan.is_shipped(n);
        vm.needs_ship = w.week.ship;
        let (dsa_done, dsa_target) = dsa.week_counts(plan, n);
        vm.dsa_done = dsa_done as i32;
        vm.dsa_target = dsa_target as i32;
        if dsa_target > 0 {
            vm.dsa_patterns = s(dsa_patterns_text(&w.week.dsa));
        }
        let (kind, label, title, detail) = mission(plan, n);
        vm.mission_kind = kind;
        vm.mission_label = s(label);
        vm.mission_title = s(title);
        vm.mission_detail = s(detail);
        vm.resume_label = s(format!("It picks up with Week {n} when you switch exam mode off."));

        if w.week.ship && !vm.shipped {
            if let Some(hit) = hits_this_week(plan, hits).first() {
                vm.push_hint = s(format!("Pushed this week: {}", hit.name));
                vm.push_hint_url = s(&hit.url);
            }
        }
    }

    match phase {
        Phase::Before { days } => {
            vm.days_to_start = days as i32;
            vm.start_label = s(st.start.map(|d| format!("Week 1 begins {}", fmt_day(d))).unwrap_or_default());
        }
        Phase::Active { extended, .. } => {
            vm.extended = extended;
            vm.can_catchup = !extended;
            let behind = plan.behind_weeks();
            vm.behind = behind.len() as i32;
            if !behind.is_empty() {
                vm.behind_text = s(format!("{} behind. {}", plural(behind.len(), "week", "weeks"), list_weeks(&behind)));
                match plan.defer_suggestion() {
                    Some(n) => {
                        vm.defer_week = n as i32;
                        vm.defer_text = s(&rm.fall_behind.text);
                    }
                    None => vm.defer_text = s("Finish them when you can, or give yourself one more week on the current one."),
                }
            }
        }
        Phase::Finished => {
            let (done, total) = plan.overall_counts();
            vm.finish_label = s(format!("{done} of {total} items are ticked. Anything left is still open on the Roadmap tab."));
        }
        _ => {}
    }
    vm
}

/// Repositories pushed during the current calendar week, newest first.
pub fn hits_this_week<'a>(plan: &Plan, hits: &'a [RepoPush]) -> Vec<&'a RepoPush> {
    let monday = plan.week_start();
    hits.iter().filter(|h| h.pushed_at.date_naive() >= monday - Duration::days(1)).collect()
}

pub fn today_topics(plan: &Plan) -> Vec<TopicRow> {
    let Some(w) = plan.focus_week() else { return Vec::new() };
    plan.next_topics(w.week.n, 4).into_iter().map(|(key, text)| TopicRow { header: false, key: s(key), text: s(text), done: false }).collect()
}

pub fn days(plan: &Plan) -> Vec<DayBar> {
    let monday = plan.week_start();
    let labels = ["M", "T", "W", "T", "F", "S", "S"];
    (0..7)
        .map(|i| {
            let date = monday + Duration::days(i as i64);
            DayBar {
                label: s(labels[i]),
                hours: plan.st.minutes_on(date) as f32 / 60.0,
                target: plan.rm.routine_for(i as u32 + 1).map(|r| r.hours).unwrap_or(0.0),
                today: date == plan.today,
                future: date > plan.today,
            }
        })
        .collect()
}

pub fn weeks(plan: &Plan, dsa: &DsaView) -> Vec<WeekCard> {
    let rm = plan.rm;
    let all = plan.weeks();
    all.iter()
        .enumerate()
        .map(|(i, w)| {
            let n = w.week.n;
            let month = &rm.months[w.month];
            let (dsa_done, dsa_target) = dsa.week_counts(plan, n);
            WeekCard {
                n: n as i32,
                month: w.month as i32 + 1,
                month_first: i == 0 || all[i - 1].month != w.month,
                month_last: i + 1 == all.len() || all[i + 1].month != w.month,
                month_title: s(&month.title),
                month_goal: s(&month.goal),
                month_progress: plan.month_progress(w.month),
                title: s(&w.week.title),
                build: s(&w.week.build),
                dates: s(plan.week_dates(n).map(|(a, b)| fmt_range(a, b)).unwrap_or_default()),
                progress: plan.week_progress(n),
                status: status_code(plan.status(n)),
                deferred: plan.st.deferred.contains(&n),
                critical: rm.is_critical(n),
                shipped: plan.is_shipped(n),
                project: s(project_label(rm, &w.week.project)),
                dsa_done: dsa_done as i32,
                dsa_target: dsa_target as i32,
            }
        })
        .collect()
}

pub fn roadmap_summary(plan: &Plan) -> String {
    let weeks = plan.slot_count();
    match plan.finish_date() {
        Some(end) => format!("{weeks} weeks · finishes {}", fmt_long(end)),
        None => format!("{weeks} weeks"),
    }
}

pub fn detail(plan: &Plan, n: u32, dsa: &DsaView) -> WeekDetail {
    let rm = plan.rm;
    let st = plan.st;
    let Some(w) = rm.week(n) else { return WeekDetail::default() };
    let (done, total) = plan.week_counts(n);
    let (dsa_done, dsa_target) = dsa.week_counts(plan, n);
    let ship = st.ships.get(&n);
    WeekDetail {
        n: n as i32,
        month: w.month as i32 + 1,
        title: s(&w.week.title),
        month_title: s(&rm.months[w.month].title),
        dates: s(plan.week_dates(n).map(|(a, b)| fmt_range(a, b).to_uppercase()).unwrap_or_default()),
        progress: plan.week_progress(n),
        done: done as i32,
        total: total as i32,
        status: status_code(plan.status(n)),
        build: s(&w.week.build),
        build_done: st.builds.contains_key(&n),
        project: s(project_label(rm, &w.week.project).to_uppercase()),
        needs_ship: w.week.ship,
        ship_url: s(ship.map(|x| x.url.as_str()).unwrap_or("")),
        ship_date: s(ship.and_then(|x| x.date).map(fmt_day).unwrap_or_default()),
        note: s(st.notes.get(&n).map(|x| x.as_str()).unwrap_or("")),
        deferred: st.deferred.contains(&n),
        can_defer: plan.can_defer(n),
        critical: rm.is_critical(n),
        critical_text: s(&rm.fall_behind.text),
        has_github_user: !st.settings.github_user.is_empty(),
        detail: s(&w.week.detail),
        dsa_done: dsa_done as i32,
        dsa_target: dsa_target as i32,
        dsa_patterns: s(if dsa_target > 0 { dsa_patterns_text(&w.week.dsa) } else { String::new() }),
    }
}

pub fn detail_topics(plan: &Plan, n: u32) -> Vec<TopicRow> {
    let Some(w) = plan.rm.week(n) else { return Vec::new() };
    let mut rows = Vec::new();
    for (gi, g) in w.week.groups.iter().enumerate() {
        rows.push(TopicRow { header: true, key: s(format!("h{gi}")), text: s(g.title.to_uppercase()), done: false });
        for (ii, item) in g.items.iter().enumerate() {
            let key = w.week.topic_key(gi, ii);
            rows.push(TopicRow { header: false, done: plan.st.topics.contains_key(&key), key: s(key), text: s(item) });
        }
    }
    rows
}

pub fn detail_links(plan: &Plan, n: u32) -> Vec<LinkRow> {
    plan.rm
        .week(n)
        .map(|w| w.week.links.iter().map(|l| LinkRow { label: s(&l.label), url: s(&l.url), host: s(host_of(&l.url)) }).collect())
        .unwrap_or_default()
}

pub fn repo_hits(plan: &Plan, hits: &[RepoPush], n: u32) -> Vec<RepoHit> {
    if plan.is_shipped(n) {
        return Vec::new();
    }
    hits.iter()
        .take(4)
        .map(|h| RepoHit { name: s(&h.name), url: s(&h.url), when: s(format!("Last push {}", fmt_day(h.pushed_at.date_naive()))) })
        .collect()
}

pub fn projects(plan: &Plan) -> Vec<ProjectCard> {
    let rm = plan.rm;
    let stages = rm.project_stages.len();
    rm.projects
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut bits = 0;
            let mut done = 0;
            for sidx in 0..stages {
                if plan.st.stage_done(&p.id, sidx) {
                    bits |= 1 << sidx;
                    done += 1;
                }
            }
            let next = match (0..stages).find(|i| !plan.st.stage_done(&p.id, *i)) {
                Some(i) => format!("Next: {}", rm.project_stages[i]),
                None => "All steps done".to_string(),
            };
            ProjectCard {
                next: s(next),
                id: s(&p.id),
                n: i as i32 + 1,
                week: p.week as i32,
                month: rm.week(p.week).map(|w| w.month as i32 + 1).unwrap_or(1),
                title: s(&p.title),
                desc: s(&p.desc),
                bits,
                done,
                total: stages as i32,
            }
        })
        .collect()
}

pub fn projects_finished(rm: &Roadmap, st: &State) -> usize {
    let stages = rm.project_stages.len();
    rm.projects.iter().filter(|p| stages > 0 && (0..stages).all(|i| st.stage_done(&p.id, i))).count()
}

pub fn ship_dots(plan: &Plan) -> Vec<ShipDot> {
    plan.weeks()
        .iter()
        .map(|w| {
            let n = w.week.n;
            let state = if !w.week.ship {
                if plan.week_kept(n) {
                    1
                } else {
                    4
                }
            } else if plan.is_shipped(n) {
                1
            } else {
                match plan.status(n) {
                    WeekStatus::Current => 2,
                    WeekStatus::Behind => 3,
                    _ => 0,
                }
            };
            ShipDot { n: n as i32, state }
        })
        .collect()
}

/// Open entries (not yet an offer or closed) are urgent from a week before their deadline.
fn is_due_soon(o: &crate::state::Outreach, today: NaiveDate) -> bool {
    o.status <= 2 && o.deadline.is_some_and(|d| d <= today + Duration::days(7))
}

pub fn outreach(st: &State, today: NaiveDate) -> Vec<OutreachRow> {
    st.outreach
        .iter()
        .rev()
        .map(|o| OutreachRow {
            id: o.id as i32,
            name: s(&o.name),
            channel: s(&o.channel),
            note: s(&o.note),
            status: o.status as i32,
            date: s(o.date.map(fmt_short).unwrap_or_default()),
            due: s(o.deadline.map(|d| format!("Due {}", fmt_short(d))).unwrap_or_default()),
            due_soon: is_due_soon(o, today),
        })
        .collect()
}

/// One line for Today about open entries due within a week.
pub fn due_hint(st: &State, today: NaiveDate) -> String {
    let mut due: Vec<&crate::state::Outreach> =
        st.outreach.iter().filter(|o| o.status <= 2 && o.deadline.is_some_and(|d| d >= today && d <= today + Duration::days(7))).collect();
    due.sort_by_key(|o| (o.deadline, o.id));
    let Some(first) = due.first() else { return String::new() };
    let date = first.deadline.unwrap_or(today);
    let when = match (date - today).num_days() {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        _ => date.format("%a").to_string(),
    };
    match due.len() - 1 {
        0 => format!("Due {when}: {}", first.name),
        1 => format!("Due {when}: {} (+1 more this week)", first.name),
        n => format!("Due {when}: {} (+{n} more this week)", first.name),
    }
}

pub fn outreach_vm(plan: &Plan) -> OutreachVM {
    let rm = plan.rm;
    let st = plan.st;
    let c = &rm.outreach;
    let names = c.status_names();
    let stat_names = c.stat_names();
    let target = c.target.max(1);
    let month_now = match plan.phase() {
        Phase::Finished => u32::MAX,
        _ => plan.focus_week().map(|w| w.month as u32 + 1).unwrap_or(1),
    };
    let unlocked = month_now >= c.from_month;
    let monday = plan.week_start();
    let client = st.has_client();
    OutreachVM {
        sent: st.outreach_sent() as i32,
        target: target as i32,
        replied: st.outreach.iter().filter(|o| (1..=3).contains(&o.status)).count() as i32,
        calls: st.outreach.iter().filter(|o| o.status == 2 || o.status == 3).count() as i32,
        won: st.outreach_with_status(3) as i32,
        progress: (st.outreach_sent() as f32 / target as f32).min(1.0),
        unlocked,
        lock_text: s(if unlocked {
            c.pitch_text()
        } else {
            format!("{} starts in Month {}. {} logged early still count.", c.tab, c.from_month, capitalise(&c.unit))
        }),
        pricing: s(&c.pricing),
        tip: s(&c.tip),
        this_week: st.outreach.iter().filter(|o| o.date.is_some_and(|d| d >= monday && d <= monday + Duration::days(6))).count() as i32,
        client,
        client_manual: st.client_won,
        eyebrow: s(&c.eyebrow),
        title: s(&c.tab),
        unit_label: s(format!("{} SENT", c.unit.to_uppercase())),
        list_label: s(c.unit.to_uppercase()),
        goal_title: s(if client { format!("{} landed", c.goal) } else { c.goal.clone() }),
        goal_text: s(if client { c.goal_done.clone() } else { format!("Mark {} as {}, or tick this.", c.unit_with_article(), names[3]) }),
        note_title: s(&c.note_title),
        log_label: s(format!("Log {}", c.unit_with_article())),
        who: s(&c.who),
        empty_text: s(format!("Each {} you log counts toward the target. Tap one later to update where it stands.", c.unit_singular())),
        stat_replied: s(&stat_names[0]),
        stat_calls: s(&stat_names[1]),
        stat_won: s(&stat_names[2]),
    }
}

pub fn months(plan: &Plan) -> Vec<MonthCard> {
    plan.rm
        .months
        .iter()
        .enumerate()
        .map(|(mi, m)| MonthCard {
            n: mi as i32 + 1,
            title: s(&m.title),
            goal: s(&m.goal),
            checkpoint: s(&m.checkpoint),
            progress: plan.month_progress(mi),
            weeks_done: m.weeks.iter().filter(|w| plan.week_complete(w.n)).count() as i32,
            weeks_total: m.weeks.len() as i32,
        })
        .collect()
}

pub fn checks(rm: &Roadmap, st: &State) -> Vec<CheckRow> {
    let mut rows = Vec::new();
    for (mi, m) in rm.months.iter().enumerate() {
        for (ci, text) in m.checks.iter().enumerate() {
            let key = format!("m{mi}.c{ci}");
            rows.push(CheckRow { done: st.checks.contains(&key), key: s(key), text: s(text), month: mi as i32 + 1 });
        }
    }
    rows
}

pub fn explains(rm: &Roadmap, st: &State) -> Vec<ExplainRow> {
    let mut rows = Vec::new();
    for (mi, m) in rm.months.iter().enumerate() {
        for (ei, text) in m.explain.iter().enumerate() {
            let key = format!("m{mi}.e{ei}");
            rows.push(ExplainRow {
                rating: st.explain.get(&key).copied().unwrap_or(0) as i32,
                key: s(key),
                text: s(format!("Explain: {text}")),
                month: mi as i32 + 1,
            });
        }
    }
    rows
}

pub fn profiles(rm: &Roadmap, st: &State) -> Vec<CheckRow> {
    rm.profiles.iter().enumerate().map(|(i, text)| CheckRow { key: s(i.to_string()), text: s(text), done: st.profiles.contains(&i), month: 0 }).collect()
}

pub fn goals(plan: &Plan) -> Vec<GoalRow> {
    let rm = plan.rm;
    let st = plan.st;
    let mut rows = Vec::new();
    if !rm.projects.is_empty() {
        let stages = rm.project_stages.len().max(1);
        let flags: usize = rm.projects.iter().map(|p| (0..stages).filter(|i| st.stage_done(&p.id, *i)).count()).sum();
        let finished = projects_finished(rm, st);
        rows.push(GoalRow {
            text: s("Portfolio projects, deployed and with demo videos"),
            value: s(format!("{finished}/{}", rm.projects.len())),
            progress: flags as f32 / (stages * rm.projects.len()) as f32,
            done: finished == rm.projects.len(),
        });
    }
    if !rm.profiles.is_empty() {
        let live = rm.profiles.iter().enumerate().filter(|(i, _)| st.profiles.contains(i)).count();
        rows.push(GoalRow {
            text: s("Profiles live"),
            value: s(format!("{live}/{}", rm.profiles.len())),
            progress: live as f32 / rm.profiles.len() as f32,
            done: live == rm.profiles.len(),
        });
    }
    if rm.outreach.target > 0 {
        let sent = st.outreach_sent();
        rows.push(GoalRow {
            text: s(&rm.outreach.progress_label),
            value: s(format!("{sent}/{}", rm.outreach.target)),
            progress: (sent as f32 / rm.outreach.target as f32).min(1.0),
            done: sent as u32 >= rm.outreach.target,
        });
        rows.push(GoalRow {
            text: s(&rm.outreach.goal_line),
            value: s(if st.has_client() { "Yes" } else { "Not yet" }),
            progress: if st.has_client() { 1.0 } else { 0.0 },
            done: st.has_client(),
        });
    }
    rows
}

pub fn stats(plan: &Plan) -> StatsVM {
    let topics_total: usize = plan.weeks().iter().map(|w| w.week.topic_count()).sum();
    let topics_done: usize = plan.weeks().iter().map(|w| plan.topics_done(w.week.n)).sum();
    StatsVM {
        overall: plan.overall_progress(),
        hours: s(fmt_hours(plan.st.total_minutes())),
        weeks_kept: plan.weeks_kept() as i32,
        weeks_total: plan.weeks().len() as i32,
        topics_done: topics_done as i32,
        topics_total: topics_total as i32,
        finish: s(plan.finish_date().map(fmt_long).unwrap_or_default()),
        streak: plan.streak() as i32,
    }
}

pub fn courses(rm: &Roadmap) -> Vec<CourseRow> {
    rm.courses.iter().map(|c| CourseRow { label: s(&c.label), url: s(&c.url), covers: s(&c.covers), weeks: s(&c.weeks) }).collect()
}

pub fn start_options(today: NaiveDate) -> Vec<StartOption> {
    let monday = crate::plan::monday_of(today);
    let this_sub = if monday == today { format!("{} · today", fmt_day(monday)) } else { format!("{} · already under way", fmt_day(monday)) };
    let days_to_next = (monday + Duration::days(7) - today).num_days();
    vec![
        StartOption { title: s("This week"), sub: s(this_sub) },
        StartOption { title: s("Next week"), sub: s(format!("{} · in {}", fmt_day(monday + Duration::days(7)), plural(days_to_next as usize, "day", "days"))) },
        StartOption { title: s("In two weeks"), sub: s(fmt_day(monday + Duration::days(14))) },
    ]
}

pub fn settings(plan: &Plan, native: bool) -> SettingsVM {
    let st = plan.st;
    let phase = plan.phase();
    SettingsVM {
        start_label: s(st.start.map(fmt_day).unwrap_or_default()),
        finish_label: s(plan.finish_date().map(|d| format!("Finishes {}", fmt_long(d))).unwrap_or_default()),
        exam_mode: st.exam_since.is_some(),
        catchup_active: matches!(phase, Phase::Active { extended: true, .. }),
        can_catchup: matches!(phase, Phase::Active { extended: false, .. }),
        reminders: st.settings.reminders,
        reminder_time: s(fmt_clock(st.settings.hour, st.settings.minute)),
        github_user: s(&st.settings.github_user),
        roadmap_title: s(&plan.rm.title),
        version: s(env!("CARGO_PKG_VERSION")),
        native,
    }
}

/// The plan week a roadmap carries on with when it is picked up again today.
pub fn resume_week(rm: &Roadmap, st: &State, today: NaiveDate) -> Option<u32> {
    let resumed = st.resumed(today);
    Plan::new(rm, &resumed, today).focus_week().map(|w| w.week.n)
}

/// The minor roadmap's card on Today and its section on Progress.
pub fn minor_card(plan: &Plan) -> MinorCard {
    let rm = plan.rm;
    let st = plan.st;
    let phase = plan.phase();
    let mut card = MinorCard {
        title: s(&rm.title),
        phase: match phase {
            Phase::NotStarted => 0,
            Phase::Before { .. } => 1,
            Phase::Active { .. } => 2,
            Phase::Paused { .. } => 3,
            Phase::Finished => 4,
        },
        week_count: plan.slot_count() as i32,
        overall: plan.overall_progress(),
        weeks_kept: plan.weeks_kept() as i32,
        weeks_total: plan.weeks().len() as i32,
        hours: s(fmt_hours(st.total_minutes())),
        hours_week: plan.week_minutes() as f32 / 60.0,
        budget_min: rm.budget.min_hours,
        budget_max: rm.budget.max_hours,
        finish: s(plan.finish_date().map(fmt_long).unwrap_or_default()),
        ..Default::default()
    };
    if let Some(w) = plan.focus_week() {
        let n = w.week.n;
        card.week_n = n as i32;
        card.month_n = w.month as i32 + 1;
        card.week_title = s(&w.week.title);
        card.week_progress = plan.week_progress(n);
    }
    let routine = plan.routine_today();
    card.today_kind = routine.map(|r| kind_code(&r.kind)).unwrap_or(1);
    card.today = s(match (phase, routine) {
        (Phase::Active { .. }, Some(r)) if !r.label.is_empty() => format!("{} today · {}", r.title, r.label),
        (Phase::Active { .. }, Some(r)) => r.title.clone(),
        (Phase::Active { .. }, None) => "Nothing planned today".to_string(),
        (Phase::Before { days }, _) => match days {
            1 => "Week 1 starts tomorrow".to_string(),
            d => format!("Week 1 starts in {d} days"),
        },
        (Phase::Paused { .. }, _) => "Paused while exam mode is on".to_string(),
        (Phase::Finished, _) => format!("All {} weeks done", plan.slot_count()),
        (Phase::NotStarted, _) => String::new(),
    });
    if let Phase::Active { .. } = phase {
        card.behind = plan.behind_weeks().len() as i32;
    }
    card.status = s(match card.week_n {
        0 => format!("{}%", (card.overall * 100.0).round() as i32),
        n => format!("Week {n} of {} · {}%", card.week_count, (card.overall * 100.0).round() as i32),
    });
    card
}

/// The next few topics of the minor's current week, for its card on Today.
pub fn minor_topics(plan: &Plan) -> Vec<TopicRow> {
    if !matches!(plan.phase(), Phase::Active { .. }) {
        return Vec::new();
    }
    let Some(w) = plan.focus_week() else { return Vec::new() };
    plan.next_topics(w.week.n, 3).into_iter().map(|(key, text)| TopicRow { header: false, key: s(key), text: s(text), done: false }).collect()
}

/// One row per roadmap in the Settings list. `major` is the one in use and
/// `minor` the one running next to it; the others are looked up with `archived`.
pub fn roadmap_rows(
    library: &[Roadmap],
    major: (&Roadmap, &State),
    minor: Option<(&Roadmap, &State)>,
    archived: impl Fn(&str) -> Option<State>,
    today: NaiveDate,
) -> Vec<RoadmapRow> {
    library
        .iter()
        .map(|rm| {
            let running = [Some(major), minor].into_iter().flatten().find(|(r, _)| r.id == rm.id);
            let is_active = running.is_some();
            let state = match running {
                Some((_, st)) => Some(st.clone()),
                None => archived(&rm.id),
            };
            let progress = state.as_ref().map(|st| Plan::new(rm, st, today).overall_progress()).unwrap_or(0.0);
            let (status, chip) = match &state {
                _ if is_active && rm.is_minor() => (1, "Running · tap to stop".to_string()),
                _ if is_active => (1, "Active".to_string()),
                Some(st) if st.start.is_some() => {
                    // The week it was set aside (or went into exam mode).
                    let since = st.paused_since.or(st.exam_since).and_then(|w| st.start.map(|start| start + Duration::days(w * 7)));
                    match since {
                        Some(date) => (2, format!("Paused · since {}", fmt_short(date))),
                        None => (0, "Not started".to_string()),
                    }
                }
                _ => (0, "Not started".to_string()),
            };
            RoadmapRow { id: s(&rm.id), title: s(&rm.title), subtitle: s(&rm.subtitle), progress, status, chip: s(chip), minor: rm.is_minor() }
        })
        .collect()
}

/// The file the Android side reads for the daily reminder and the widget.
/// Everything is worked out here so the Java code only has to look up
/// today's date.
pub fn schedule_json(rm: &Roadmap, st: &State, minor: Option<(&Roadmap, &State)>, today: NaiveDate) -> String {
    let mut days = serde_json::Map::new();
    for offset in 0..28 {
        let date = today + Duration::days(offset);
        let plan = Plan::new(rm, st, date);
        let total = plan.slot_count();
        let mut entry = serde_json::Map::new();
        match plan.phase() {
            Phase::NotStarted => {
                entry.insert("line1".into(), json!(rm.title.to_uppercase()));
                entry.insert("line2".into(), json!("Open the app to pick a start date"));
                entry.insert("line3".into(), json!(""));
            }
            Phase::Before { days: left } => {
                entry.insert("line1".into(), json!("STARTING SOON"));
                entry.insert("line2".into(), json!(if left == 1 { "Week 1 starts tomorrow".to_string() } else { format!("Week 1 starts in {left} days") }));
                entry.insert("line3".into(), json!(rm.title));
                if left == 1 {
                    entry.insert("title".into(), json!("Week 1 starts tomorrow"));
                    entry.insert("body".into(), json!(rm.rule));
                }
            }
            Phase::Paused { next_slot } => {
                let next = plan.week_in_slot(next_slot).map(|w| w.week.n).unwrap_or(0);
                entry.insert("line1".into(), json!("EXAM MODE"));
                entry.insert("line2".into(), json!("Revision only"));
                entry.insert("line3".into(), json!(format!("Resumes with Week {next}")));
            }
            Phase::Finished => {
                entry.insert("line1".into(), json!("ROADMAP DATES DONE"));
                entry.insert("line2".into(), json!(rm.title));
                entry.insert("line3".into(), json!(format!("{}% complete", (plan.overall_progress() * 100.0).round() as i32)));
                entry.insert("pct".into(), json!((plan.overall_progress() * 100.0).round() as i32));
            }
            Phase::Active { slot, .. } => {
                if let Some(w) = plan.week_in_slot(slot) {
                    let n = w.week.n;
                    let (kind, label, title, detail) = mission(&plan, n);
                    let routine = plan.routine_today();
                    entry.insert("line1".into(), json!(format!("WEEK {n} OF {total}")));
                    entry.insert("line2".into(), json!(w.week.title));
                    entry.insert(
                        "line3".into(),
                        json!(routine.map(|r| format!("{} · {}", r.title, r.label)).unwrap_or_default()),
                    );
                    entry.insert("pct".into(), json!((plan.week_progress(n) * 100.0).round() as i32));
                    // No reminder on rest days.
                    if kind != 1 {
                        let head = if label.is_empty() { format!("Week {n}") } else { format!("Week {n} · {}", routine.map(|r| r.title.as_str()).unwrap_or("")) };
                        entry.insert("title".into(), json!(format!("{head}: {title}")));
                        let body = match minor.and_then(|(rm, st)| minor_line(rm, st, date)) {
                            Some(line) => format!("{detail}\n{line}"),
                            None => detail,
                        };
                        entry.insert("body".into(), json!(body));
                    }
                }
            }
        }
        days.insert(date.format("%Y-%m-%d").to_string(), serde_json::Value::Object(entry));
    }
    let plan = Plan::new(rm, st, today);
    json!({
        "enabled": st.settings.reminders,
        "hour": st.settings.hour,
        "minute": st.settings.minute,
        "overall": (plan.overall_progress() * 100.0).round() as i32,
        "streak": plan.streak(),
        "roadmap": rm.title,
        "days": days,
    })
    .to_string()
}

/// One line for the daily reminder about the minor roadmap, on days it has
/// something planned: "+ Servers & DevOps · Week 2: Learn, 1 h".
pub fn minor_line(rm: &Roadmap, st: &State, date: NaiveDate) -> Option<String> {
    let plan = Plan::new(rm, st, date);
    let Phase::Active { slot, .. } = plan.phase() else { return None };
    let week = plan.week_in_slot(slot)?;
    let routine = plan.routine_today().filter(|r| r.kind != "rest")?;
    let what = if routine.label.is_empty() { routine.title.clone() } else { format!("{}, {}", routine.title, routine.label) };
    Some(format!("+ {} · Week {}: {what}", rm.title, week.week.n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Ship;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn greetings_follow_the_hour() {
        assert_eq!(greeting(4), "Good evening");
        assert_eq!(greeting(5), "Good morning");
        assert_eq!(greeting(11), "Good morning");
        assert_eq!(greeting(12), "Good afternoon");
        assert_eq!(greeting(17), "Good afternoon");
        assert_eq!(greeting(18), "Good evening");
        assert_eq!(greeting(23), "Good evening");
    }

    #[test]
    fn explain_labels_keep_their_capitals() {
        let rm = Roadmap::parse(crate::roadmap::INTERNSHIP_ROADMAP).unwrap();
        let st = State::fresh(&rm);
        let rows = explains(&rm, &st);
        assert!(!rows.is_empty());
        let source: Vec<&String> = rm.months.iter().flat_map(|m| m.explain.iter()).collect();
        assert_eq!(rows.len(), source.len());
        for (row, text) in rows.iter().zip(source) {
            assert_eq!(row.text.as_str(), format!("Explain: {text}"));
        }
    }

    /// An empty DSA log, for tests that are about something else.
    fn no_dsa() -> DsaView<'static> {
        let state: &'static crate::dsa::DsaState = Box::leak(Box::new(crate::dsa::DsaState::new(d(2026, 11, 1))));
        DsaView::new(state, crate::dsa::Catalog::bundled())
    }

    #[test]
    fn formatting() {
        assert_eq!(fmt_hours(0), "0");
        assert_eq!(fmt_hours(90), "1.5");
        assert_eq!(fmt_hours(120), "2");
        assert_eq!(fmt_hours(100), "1.7");
        assert_eq!(fmt_minutes(45), "45 min");
        assert_eq!(fmt_minutes(60), "1 h");
        assert_eq!(fmt_minutes(95), "1 h 35 min");
        assert_eq!(fmt_clock(19, 0), "7:00 pm");
        assert_eq!(fmt_clock(0, 30), "12:30 am");
        assert_eq!(fmt_clock(12, 5), "12:05 pm");
        assert_eq!(fmt_range(d(2026, 11, 9), d(2026, 11, 15)), "9–15 Nov");
        assert_eq!(fmt_range(d(2026, 11, 30), d(2026, 12, 6)), "30 Nov – 6 Dec");
        assert_eq!(host_of("https://www.python-httpx.org/"), "python-httpx.org");
        assert_eq!(list_weeks(&[1, 2, 3]), "Weeks 1, 2 and 3 are not finished.");
    }

    #[test]
    fn today_view_for_a_learning_day() {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 11, 9));
        st.add_minutes(d(2026, 11, 12), 90);
        let plan = Plan::new(&rm, &st, d(2026, 11, 12)); // Thursday
        let vm = today(&plan, &[], &no_dsa());
        assert_eq!(vm.phase, 2);
        assert_eq!(vm.week_n, 1);
        assert_eq!(vm.mission_kind, 0);
        assert_eq!(vm.mission_label, "LEARN · ~2 H");
        assert_eq!(vm.mission_title, "Virtual envs (venv / uv)");
        assert_eq!(vm.hours_label, "1.5");
        assert_eq!(vm.week_total, 14);
        let bars = days(&plan);
        assert_eq!(bars.len(), 7);
        assert!(bars[3].today && bars[4].future && !bars[2].future);
        assert_eq!(bars[3].hours, 1.5);
        assert_eq!(today_topics(&plan).len(), 4);
    }

    #[test]
    fn roadmap_cards_mark_month_edges() {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 11, 9));
        let plan = Plan::new(&rm, &st, d(2026, 11, 12));
        let cards = weeks(&plan, &no_dsa());
        assert_eq!(cards.len(), 12);
        assert!(cards[0].month_first && !cards[0].month_last);
        assert!(cards[3].month_last && cards[4].month_first);
        assert_eq!(cards[3].project, "Project 1");
        assert_eq!(cards[0].status, 1);
        assert_eq!(cards[0].dates, "9–15 Nov");
        assert_eq!(roadmap_summary(&plan), "12 weeks · finishes Sun 31 Jan 2027");
    }

    #[test]
    fn schedule_file_skips_rest_days_and_exam_weeks() {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 11, 9));
        st.settings.reminders = true;
        let v: serde_json::Value = serde_json::from_str(&schedule_json(&rm, &st, None, d(2026, 11, 12))).unwrap();
        assert_eq!(v["enabled"], true);
        assert_eq!(v["hour"], 19);
        let thu = &v["days"]["2026-11-12"];
        assert_eq!(thu["line1"], "WEEK 1 OF 12");
        assert!(thu["title"].as_str().unwrap().starts_with("Week 1 · Learn"));
        assert!(v["days"]["2026-11-13"].get("title").is_none(), "Friday is a rest day");
        assert!(v["days"]["2026-11-14"]["title"].as_str().unwrap().contains("Build"));
        assert_eq!(v["days"]["2026-11-16"]["line1"], "WEEK 2 OF 12");
        assert_eq!(v["days"].as_object().unwrap().len(), 28);

        crate::plan::set_exam_mode(&rm, &mut st, d(2026, 11, 12), true);
        let v: serde_json::Value = serde_json::from_str(&schedule_json(&rm, &st, None, d(2026, 11, 12))).unwrap();
        assert_eq!(v["days"]["2026-11-12"]["line1"], "EXAM MODE");
        assert!(v["days"]["2026-11-12"].get("title").is_none());
    }

    #[test]
    fn goals_follow_state() {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 11, 9));
        for i in 0..5 {
            st.toggle_stage("p1", i, 5);
        }
        st.ships.insert(1, Ship { url: "https://github.com/a/b".into(), date: None });
        let plan = Plan::new(&rm, &st, d(2026, 11, 12));
        let g = goals(&plan);
        assert_eq!(g.len(), 4);
        assert_eq!(g[0].value, "1/4");
        assert_eq!(g[3].value, "Not yet");
        assert_eq!(ship_dots(&plan)[0].state, 1);
        assert_eq!(ship_dots(&plan)[11].state, 4);
        assert_eq!(projects(&plan)[0].bits, 31);
    }

    #[test]
    fn a_project_card_names_its_next_step() {
        let rm = Roadmap::default_roadmap();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 11, 9));
        let first = |st: &State| projects(&Plan::new(&rm, st, d(2026, 11, 12)))[0].next.to_string();
        assert_eq!(first(&st), format!("Next: {}", rm.project_stages[0]));
        st.toggle_stage("p1", 0, 5);
        st.toggle_stage("p1", 1, 5);
        assert_eq!(first(&st), format!("Next: {}", rm.project_stages[2]));
        for i in 2..5 {
            st.toggle_stage("p1", i, 5);
        }
        assert_eq!(first(&st), "All steps done");
    }

    fn applications() -> (Roadmap, State) {
        let rm = Roadmap::parse(crate::roadmap::INTERNSHIP_ROADMAP).unwrap();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 11, 30));
        (rm, st)
    }

    fn entry(id: u32, name: &str, status: u8, deadline: Option<NaiveDate>) -> crate::state::Outreach {
        crate::state::Outreach { id, name: name.into(), status, deadline, ..Default::default() }
    }

    #[test]
    fn due_soon_line_covers_open_entries_within_a_week() {
        let (_, mut st) = applications();
        let today = d(2026, 11, 30);
        assert_eq!(due_hint(&st, today), "");
        st.outreach.push(entry(1, "Google Student Researcher", 0, Some(d(2026, 12, 4))));
        assert_eq!(due_hint(&st, today), "Due Fri: Google Student Researcher");
        st.outreach.push(entry(2, "Acme", 1, Some(d(2026, 12, 1))));
        assert_eq!(due_hint(&st, today), "Due tomorrow: Acme (+1 more this week)");
        // An offer, a rejection, or a date outside the week is not urgent.
        st.outreach[1].status = 3;
        st.outreach.push(entry(3, "Later", 0, Some(d(2026, 12, 20))));
        st.outreach.push(entry(4, "Closed", 4, Some(d(2026, 12, 2))));
        st.outreach.push(entry(5, "No date", 0, None));
        assert_eq!(due_hint(&st, today), "Due Fri: Google Student Researcher");
        assert_eq!(due_hint(&st, d(2026, 12, 4)), "Due today: Google Student Researcher");
        assert_eq!(due_hint(&st, d(2026, 12, 5)), "");
        let rows = outreach(&st, today);
        let google = rows.iter().find(|r| r.name == "Google Student Researcher").unwrap();
        assert_eq!(google.due, "Due 4 Dec");
        assert!(google.due_soon);
        assert!(!rows.iter().find(|r| r.name == "Later").unwrap().due_soon);
        assert_eq!(rows.iter().find(|r| r.name == "No date").unwrap().due, "");
        // It reaches the Today screen too.
        let (rm, _) = applications();
        let plan = Plan::new(&rm, &st, today);
        assert_eq!(today_view_hint(&plan), "Due Fri: Google Student Researcher");
    }

    fn today_view_hint(plan: &Plan) -> String {
        today(plan, &[], &no_dsa()).due_hint.to_string()
    }

    #[test]
    fn tracker_screen_wording_follows_the_roadmap() {
        let (rm, st) = applications();
        let plan = Plan::new(&rm, &st, d(2026, 11, 30));
        let v = outreach_vm(&plan);
        assert_eq!((v.title.as_str(), v.eyebrow.as_str()), ("Applications", "GET AN INTERNSHIP"));
        assert_eq!(v.unit_label, "APPLICATIONS SENT");
        assert_eq!(v.log_label, "Log an application");
        assert_eq!(v.goal_title, "Internship offer");
        assert_eq!(v.goal_text, "Mark an application as Offer, or tick this.");
        assert_eq!(v.note_title, "WHERE TO APPLY");
        assert_eq!(v.lock_text, "100 applications by the end of April, then one internship offer.");
        let g = goals(&plan);
        assert_eq!(g.last().unwrap().text, "An internship offer");
        assert_eq!(g[g.len() - 2].text, "Applications sent");

        // The freelancing roadmap keeps its old wording.
        let free = Roadmap::default_roadmap();
        let st = State::fresh(&free);
        let plan = Plan::new(&free, &st, d(2026, 11, 12));
        let v = outreach_vm(&plan);
        assert_eq!((v.title.as_str(), v.eyebrow.as_str()), ("Outreach", "GET CLIENTS"));
        assert_eq!(v.unit_label, "MESSAGES SENT");
        assert_eq!(v.log_label, "Log a message");
        assert_eq!(v.goal_title, "First paid client");
        assert_eq!(v.goal_text, "Mark a message as Won, or tick this.");
        assert_eq!(v.note_title, "PRICING STARTING POINT");
        assert_eq!(v.lock_text, "Outreach starts in Month 3. Messages logged early still count.");
        let g = goals(&plan);
        assert_eq!(g[g.len() - 2].text, "Personalised outreach messages");
        assert_eq!(g[g.len() - 1].text, "A paid client, even a small one");
    }

    #[test]
    fn roadmap_list_shows_active_paused_and_not_started() {
        let free = Roadmap::default_roadmap();
        let (intern, _) = applications();
        let library = vec![free.clone(), intern.clone()];
        let mut st = State::fresh(&free);
        st.start = Some(d(2026, 11, 30));
        st.ships.insert(1, crate::state::Ship { url: "https://github.com/a/b".into(), date: None });
        let today = d(2026, 12, 9);

        // Freelancing is active, the internship was never opened.
        let rows = roadmap_rows(&library, (&free, &st), None, |_| None, today);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].status, rows[0].chip.as_str()), (1, "Active"));
        assert!(rows[0].progress > 0.0);
        assert_eq!((rows[1].status, rows[1].chip.as_str()), (0, "Not started"));
        assert_eq!(rows[1].title, "Summer Internship 2027");

        // After switching, the freelancing roadmap shows as paused since its week began.
        let paused = st.paused(today);
        let rows = roadmap_rows(&library, (&intern, &State::fresh(&intern)), None, |id| (id == free.id).then(|| paused.clone()), today);
        assert_eq!((rows[0].status, rows[0].chip.as_str()), (2, "Paused · since 7 Dec"));
        assert_eq!(rows[0].progress, Plan::new(&free, &st, today).overall_progress());
        assert_eq!((rows[1].status, rows[1].chip.as_str()), (1, "Active"));
        assert_eq!(resume_week(&free, &paused, d(2027, 1, 20)), Some(2));
    }

    #[test]
    fn week_goal_reaches_today_the_roadmap_and_the_week_page() {
        let (rm, st) = applications();
        let mut log = crate::dsa::DsaState::new(d(2026, 11, 28));
        log.merge_sync([
            ("two-sum".to_string(), d(2026, 12, 8), String::new()),
            ("valid-palindrome".to_string(), d(2026, 12, 9), String::new()),
            ("climbing-stairs".to_string(), d(2026, 12, 9), String::new()),
        ]);
        let view = DsaView::new(&log, crate::dsa::Catalog::bundled());
        let plan = Plan::new(&rm, &st, d(2026, 12, 9)); // week 2
        let t = today(&plan, &[], &view);
        assert_eq!((t.dsa_done, t.dsa_target), (2, 20));
        assert_eq!(t.dsa_patterns, "Arrays & Hashing, Two Pointers, Sliding Window");
        assert_eq!((t.dsa_streak, t.dsa_today), (2, 2));
        let cards = weeks(&plan, &view);
        assert_eq!((cards[1].dsa_done, cards[1].dsa_target), (2, 20));
        assert_eq!((cards[11].dsa_done, cards[11].dsa_target), (0, 0), "week 12 has no DSA goal");
        let page = detail(&plan, 2, &view);
        assert_eq!((page.dsa_done, page.dsa_target), (2, 20));
        assert!(page.detail.contains("Prefix sums"), "the longer text is on the week page");
        // The goal is its own number: it does not change the week's checklist progress.
        assert_eq!(page.total as usize, plan.week_counts(2).1);
        assert_eq!(page.done, 0);
        // A week with no goal shows nothing.
        let plan12 = Plan::new(&rm, &st, d(2027, 2, 17));
        assert_eq!(today(&plan12, &[], &view).dsa_patterns, "");
        assert_eq!(dsa_patterns_text(&[]), "any problem");
    }

    #[test]
    fn internship_text_is_short() {
        let (rm, _) = applications();
        for w in rm.weeks() {
            assert!(w.week.build.len() <= 80, "week {} build is {} characters", w.week.n, w.week.build.len());
            assert!(!w.week.build.contains('\n') && w.week.build.matches(". ").count() == 0, "week {} build should be one sentence", w.week.n);
            for g in &w.week.groups {
                for item in &g.items {
                    assert!(item.chars().count() <= 60, "week {}: \"{item}\" is {} characters", w.week.n, item.chars().count());
                }
            }
            assert!(!w.week.detail.is_empty(), "week {} should keep its longer text", w.week.n);
        }
    }

    fn devops() -> Roadmap {
        Roadmap::parse(crate::roadmap::DEVOPS_ROADMAP).unwrap()
    }

    #[test]
    fn the_minor_card_follows_its_own_plan() {
        let rm = devops();
        let mut st = State::fresh(&rm);
        st.start = Some(d(2026, 12, 7));
        // Before the start.
        let card = minor_card(&Plan::new(&rm, &st, d(2026, 12, 3)));
        assert_eq!((card.phase, card.week_n, card.week_count), (1, 1, 7));
        assert_eq!(card.today.as_str(), "Week 1 starts in 4 days");
        assert!(minor_topics(&Plan::new(&rm, &st, d(2026, 12, 3))).is_empty());
        // Monday of week 2 is a learn day; Tuesday is the major's.
        st.topics.insert("w2.g0.i0".into(), d(2026, 12, 14));
        let plan = Plan::new(&rm, &st, d(2026, 12, 14));
        let card = minor_card(&plan);
        assert_eq!((card.phase, card.week_n, card.today_kind), (2, 2, 0));
        assert_eq!(card.today.as_str(), "Learn today · 1 h");
        assert_eq!(card.status.as_str(), format!("Week 2 of 7 · {}%", (plan.overall_progress() * 100.0).round() as i32));
        assert_eq!(card.behind, 1, "week 1 was left unfinished");
        let topics = minor_topics(&plan);
        assert_eq!(topics.len(), 3);
        assert_eq!(topics[0].key.as_str(), "w2.g0.i1", "ticked topics are skipped");
        let tuesday = minor_card(&Plan::new(&rm, &st, d(2026, 12, 15)));
        assert_eq!((tuesday.today_kind, tuesday.today.as_str()), (1, "Main roadmap"));
    }

    #[test]
    fn the_reminder_mentions_the_minor_on_its_days() {
        let major = Roadmap::default_roadmap();
        let mut st = State::fresh(&major);
        st.start = Some(d(2026, 12, 7));
        st.settings.reminders = true;
        let rm = devops();
        let mut minor = State::fresh(&rm);
        minor.start = Some(d(2026, 12, 7));
        assert_eq!(minor_line(&rm, &minor, d(2026, 12, 9)).as_deref(), Some("+ Servers & DevOps · Week 1: Learn, 1 h"));
        assert_eq!(minor_line(&rm, &minor, d(2026, 12, 11)).as_deref(), Some("+ Servers & DevOps · Week 1: Lab, 2 h"));
        assert_eq!(minor_line(&rm, &minor, d(2026, 12, 10)), None, "nothing on the major's days");
        assert_eq!(minor_line(&rm, &minor, d(2026, 12, 2)), None, "nothing before it starts");

        let v: serde_json::Value = serde_json::from_str(&schedule_json(&major, &st, Some((&rm, &minor)), d(2026, 12, 7))).unwrap();
        let body = v["days"]["2026-12-09"]["body"].as_str().unwrap();
        assert!(body.ends_with("\n+ Servers & DevOps · Week 1: Learn, 1 h"), "{body}");
        let plain: serde_json::Value = serde_json::from_str(&schedule_json(&major, &st, None, d(2026, 12, 7))).unwrap();
        assert!(!plain["days"]["2026-12-09"]["body"].as_str().unwrap().contains("DevOps"));
    }

    #[test]
    fn settings_rows_mark_the_running_minor() {
        let major = Roadmap::default_roadmap();
        let st = State::fresh(&major);
        let rm = devops();
        let minor = State::fresh(&rm);
        let library = crate::roadmap::builtins();
        let rows = roadmap_rows(&library, (&major, &st), Some((&rm, &minor)), |_| None, d(2026, 12, 7));
        assert_eq!(rows.iter().map(|r| (r.status, r.minor)).collect::<Vec<_>>(), [(1, false), (0, false), (1, true), (0, true)]);
        let rows = roadmap_rows(&library, (&major, &st), None, |_| None, d(2026, 12, 7));
        assert_eq!(rows[2].status, 0);
        assert_eq!(rows[2].chip.as_str(), "Not started");
    }

    #[test]
    fn settings_rows_show_the_other_minor_as_paused_after_a_switch() {
        let major = Roadmap::default_roadmap();
        let st = State::fresh(&major);
        let tuning = Roadmap::parse(crate::roadmap::FINETUNE_ROADMAP).unwrap();
        let mut running = State::fresh(&tuning);
        running.start = Some(d(2026, 12, 7));
        let mut set_aside = State::fresh(&devops());
        set_aside.start = Some(d(2026, 11, 30));
        set_aside.paused_since = Some(1);
        let library = crate::roadmap::builtins();
        let archived = |id: &str| (id == "servers-devops-minor").then(|| set_aside.clone());
        let rows = roadmap_rows(&library, (&major, &st), Some((&tuning, &running)), archived, d(2026, 12, 9));
        let minors: Vec<_> = rows.iter().filter(|r| r.minor).map(|r| (r.id.as_str(), r.status, r.chip.as_str())).collect();
        assert_eq!(minors, [("servers-devops-minor", 2, "Paused · since 7 Dec"), ("llm-finetuning-minor", 1, "Running · tap to stop")]);
    }

    #[test]
    fn the_minor_card_and_reminder_follow_whichever_minor_runs() {
        let tuning = Roadmap::parse(crate::roadmap::FINETUNE_ROADMAP).unwrap();
        let mut st = State::fresh(&tuning);
        st.start = Some(d(2026, 12, 7));
        let wednesday = Plan::new(&tuning, &st, d(2026, 12, 9));
        let card = minor_card(&wednesday);
        assert_eq!((card.phase, card.week_n, card.week_count, card.weeks_total), (2, 1, 16, 16));
        assert_eq!(card.title.as_str(), "Fine-Tuning LLMs");
        assert_eq!(card.today.as_str(), "Learn today · 1.5 h");
        assert_eq!((card.budget_min, card.budget_max), (5.0, 6.0));
        assert_eq!(minor_topics(&wednesday).len(), 3);
        assert_eq!(minor_line(&tuning, &st, d(2026, 12, 11)).as_deref(), Some("+ Fine-Tuning LLMs · Week 1: Lab, 2.5 h"));
        assert_eq!(minor_line(&tuning, &st, d(2026, 12, 12)), None);
    }
}
