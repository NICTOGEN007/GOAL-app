//! Roadmap tracker. The UI is in `ui/*.slint`; this crate holds the data,
//! the schedule logic and the glue between the two.

pub mod dsa;
pub mod github;
pub mod leetcode;
pub mod plan;
pub mod platform;
pub mod roadmap;
pub mod state;
mod vm;
mod vm_dsa;

#[cfg(not(target_os = "android"))]
pub mod shots;

slint::include_modules!();

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::dsa::{Catalog, DsaState, View as DsaView};
use crate::github::RepoPush;
use crate::plan::Plan;
use crate::platform::Platform;
use crate::roadmap::Roadmap;
use crate::state::{Imported, Outreach, Ship, State, Storage};

thread_local! {
    static APP: RefCell<Option<Rc<RefCell<App>>>> = const { RefCell::new(None) };
}

/// Runs `f` against the running app from the UI thread.
fn with_app(f: impl FnOnce(&mut App)) {
    let app = APP.with(|a| a.borrow().clone());
    if let Some(app) = app {
        if let Ok(mut app) = app.try_borrow_mut() {
            f(&mut app);
        }
    }
}

/// List models that stay alive for the whole session. Rows are updated in
/// place so the UI can animate changes instead of rebuilding lists.
#[derive(Default)]
struct Models {
    today_topics: Rc<VecModel<TopicRow>>,
    days: Rc<VecModel<DayBar>>,
    weeks: Rc<VecModel<WeekCard>>,
    detail_topics: Rc<VecModel<TopicRow>>,
    detail_links: Rc<VecModel<LinkRow>>,
    repo_hits: Rc<VecModel<RepoHit>>,
    projects: Rc<VecModel<ProjectCard>>,
    ship_dots: Rc<VecModel<ShipDot>>,
    outreach: Rc<VecModel<OutreachRow>>,
    months: Rc<VecModel<MonthCard>>,
    checks: Rc<VecModel<CheckRow>>,
    explains: Rc<VecModel<ExplainRow>>,
    goals: Rc<VecModel<GoalRow>>,
    profiles: Rc<VecModel<CheckRow>>,
    courses: Rc<VecModel<CourseRow>>,
    roadmaps: Rc<VecModel<RoadmapRow>>,
    minor_roadmaps: Rc<VecModel<RoadmapRow>>,
    minor_topics: Rc<VecModel<TopicRow>>,
    dsa_sheets: Rc<VecModel<DsaSheetChip>>,
    dsa_rows: Rc<VecModel<DsaRow>>,
    dsa_heat: Rc<VecModel<HeatCell>>,
}

fn sync<T: Clone + PartialEq + 'static>(model: &Rc<VecModel<T>>, rows: Vec<T>) {
    if model.row_count() != rows.len() {
        model.set_vec(rows);
        return;
    }
    for (i, row) in rows.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&row) {
            model.set_row_data(i, row);
        }
    }
}

fn strings(items: impl IntoIterator<Item = impl AsRef<str>>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(items.into_iter().map(|s| SharedString::from(s.as_ref())).collect::<Vec<_>>()))
}

pub struct App {
    ui: slint::Weak<AppWindow>,
    platform: Platform,
    storage: Storage,
    /// The major roadmap and its progress.
    rm: Roadmap,
    st: State,
    /// The minor roadmap running next to it, with its progress.
    minor: Option<(Roadmap, State)>,
    /// The Roadmap tab shows the minor.
    show_minor: bool,
    /// The open week page belongs to the minor.
    detail_minor: bool,
    models: Models,
    detail_week: u32,
    hits: Vec<RepoPush>,
    github_state: i32,
    github_message: String,
    last_github_check: i64,
    pending_import: Option<Imported>,
    /// Id of the roadmap waiting for the switch confirmation.
    pending_switch: Option<String>,
    /// Id of the minor roadmap waiting for the confirmation to run it.
    pending_minor: Option<String>,
    awaiting_import_until: i64,
    /// The DSA log, shared by every roadmap.
    dsa: DsaState,
    /// A LeetCode login is saved on the phone.
    lc_logged_in: bool,
    lc_syncing: bool,
    last_lc_attempt: i64,
    awaiting_login_until: i64,
    last_schedule: String,
    last_day: chrono::NaiveDate,
    ticker: slint::Timer,
    /// Keeps "Synced 2 min ago" and the greeting current while the app stays open.
    clock_timer: slint::Timer,
    toast_timer: slint::Timer,
    celebrate_timer: slint::Timer,
}

impl App {
    fn new(ui: &AppWindow, platform: Platform) -> App {
        let storage = Storage::new(platform.data_dir());
        storage.migrate_library();
        let rm = storage.load_roadmap();
        let st = storage.load_state(&rm);
        let minor = storage.load_minor();
        // The first time the log is created fixes the fresh-start date.
        let dsa_is_new = !storage.has_dsa();
        let dsa = storage.load_dsa(platform::today());
        if dsa_is_new {
            let _ = storage.save_dsa(&dsa);
        }
        let lc_logged_in = leetcode::load_session(storage.dir()).is_some();
        App {
            ui: ui.as_weak(),
            platform,
            storage,
            rm,
            st,
            minor,
            show_minor: false,
            detail_minor: false,
            models: Models::default(),
            detail_week: 0,
            hits: Vec::new(),
            github_state: 0,
            github_message: String::new(),
            last_github_check: 0,
            pending_import: None,
            pending_switch: None,
            pending_minor: None,
            awaiting_import_until: 0,
            dsa,
            lc_logged_in,
            lc_syncing: false,
            last_lc_attempt: 0,
            awaiting_login_until: 0,
            last_schedule: String::new(),
            last_day: platform::today(),
            ticker: slint::Timer::default(),
            clock_timer: slint::Timer::default(),
            toast_timer: slint::Timer::default(),
            celebrate_timer: slint::Timer::default(),
        }
    }

    fn attach_models(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let m = &self.models;
        store.set_today_topics(m.today_topics.clone().into());
        store.set_days(m.days.clone().into());
        store.set_weeks(m.weeks.clone().into());
        store.set_detail_topics(m.detail_topics.clone().into());
        store.set_detail_links(m.detail_links.clone().into());
        store.set_repo_hits(m.repo_hits.clone().into());
        store.set_projects(m.projects.clone().into());
        store.set_ship_dots(m.ship_dots.clone().into());
        store.set_outreach(m.outreach.clone().into());
        store.set_months(m.months.clone().into());
        store.set_checks(m.checks.clone().into());
        store.set_explains(m.explains.clone().into());
        store.set_goals(m.goals.clone().into());
        store.set_profiles(m.profiles.clone().into());
        store.set_courses(m.courses.clone().into());
        store.set_roadmaps(m.roadmaps.clone().into());
        store.set_minor_roadmaps(m.minor_roadmaps.clone().into());
        store.set_minor_topics(m.minor_topics.clone().into());
        store.set_dsa_sheets(m.dsa_sheets.clone().into());
        store.set_dsa_rows(m.dsa_rows.clone().into());
        store.set_dsa_heat(m.dsa_heat.clone().into());
    }

    /// Pushes everything derived from roadmap + state into the UI.
    fn refresh(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        let today = platform::today();
        self.last_day = today;
        if self.minor.is_none() {
            self.show_minor = false;
            self.detail_minor = false;
        }
        let plan = Plan::new(&self.rm, &self.st, today);
        // The Roadmap tab and the week page can show the minor instead.
        let (view_rm, view_st) = self.track(self.show_minor);
        let view = Plan::new(view_rm, view_st, today);
        let (detail_rm, detail_st) = self.track(self.detail_minor);
        let detail = Plan::new(detail_rm, detail_st, today);
        let minor = self.minor.as_ref().map(|(rm, st)| Plan::new(rm, st, today));
        let dsa = DsaView::new(&self.dsa, Catalog::bundled());
        let m = &self.models;

        store.set_onboarded(self.st.start.is_some());
        store.set_major_title(self.rm.title.as_str().into());
        store.set_has_minor(minor.is_some());
        store.set_show_minor(self.show_minor);
        store.set_roadmap_title(view_rm.title.as_str().into());
        store.set_roadmap_subtitle(view_rm.subtitle.to_uppercase().into());
        store.set_major_subtitle(self.rm.subtitle.to_uppercase().into());
        store.set_overview(self.rm.overview.as_str().into());
        store.set_rule(self.rm.rule.as_str().into());
        store.set_outcomes(strings(&self.rm.outcomes));
        store.set_start_options(ModelRc::new(VecModel::from(vm::start_options(today))));
        // From Thursday on, most of the week's learning days are gone.
        store.set_start_default(if chrono::Datelike::weekday(&today).num_days_from_monday() >= 3 { 1 } else { 0 });
        store.set_stage_labels(strings(&view_rm.project_stages));
        store.set_channels(strings(&self.rm.outreach.channels));
        store.set_statuses(strings(self.rm.outreach.status_names()));
        store.set_tracker_label(self.rm.outreach.tab.as_str().into());

        store.set_greeting(vm::greeting(chrono::Timelike::hour(&platform::now_local())).into());
        store.set_today(vm::today(&plan, &self.hits, &dsa));
        sync(&m.today_topics, vm::today_topics(&plan));
        sync(&m.days, vm::days(&plan));
        sync(&m.weeks, vm::weeks(&view, &dsa));
        store.set_roadmap_summary(vm::roadmap_summary(&view).into());
        store.set_minor_card(minor.as_ref().map(vm::minor_card).unwrap_or_default());
        sync(&m.minor_topics, minor.as_ref().map(vm::minor_topics).unwrap_or_default());

        if self.detail_week != 0 {
            store.set_detail(vm::detail(&detail, self.detail_week, &dsa));
            sync(&m.detail_topics, vm::detail_topics(&detail, self.detail_week));
            sync(&m.detail_links, vm::detail_links(&detail, self.detail_week));
            sync(&m.repo_hits, vm::repo_hits(&detail, &self.hits, self.detail_week));
        }
        store.set_github_state(self.github_state);
        store.set_github_message(self.github_message.as_str().into());

        sync(&m.projects, vm::projects(&view));
        sync(&m.ship_dots, vm::ship_dots(&plan));
        sync(&m.outreach, vm::outreach(&self.st, today));
        store.set_outreach_vm(vm::outreach_vm(&plan));
        sync(&m.months, vm::months(&plan));
        sync(&m.checks, vm::checks(&self.rm, &self.st));
        sync(&m.explains, vm::explains(&self.rm, &self.st));
        sync(&m.goals, vm::goals(&plan));
        sync(&m.profiles, vm::profiles(&self.rm, &self.st));
        sync(&m.courses, vm::courses(&self.rm));
        store.set_stats(vm::stats(&plan));
        store.set_settings(vm::settings(&plan, self.platform.is_native()));
        let library = self.storage.library();
        let running_minor = self.minor.as_ref().map(|(rm, st)| (rm, st));
        let (minors, majors): (Vec<_>, Vec<_>) =
            vm::roadmap_rows(&library, (&self.rm, &self.st), running_minor, |id| self.storage.archived_state(id), today).into_iter().partition(|r| r.minor);
        sync(&m.roadmaps, majors);
        sync(&m.minor_roadmaps, minors);
        let conn = vm_dsa::Connection { has_session: self.lc_logged_in, syncing: self.lc_syncing, now: platform::now_secs() };
        store.set_dsa(vm_dsa::dsa_vm(&dsa, &plan, &conn));
        sync(&m.dsa_sheets, vm_dsa::sheet_chips(&dsa));
        sync(&m.dsa_rows, vm_dsa::rows(&dsa));
        sync(&m.dsa_heat, vm_dsa::heat(&dsa, today, 16));
        store.set_timer_running(self.st.timer_started.is_some());
        store.set_minor_timer_running(self.minor.as_ref().is_some_and(|(_, st)| st.timer_started.is_some()));
        self.update_timer_text();
        self.update_ticker();
    }

    /// Saves state and refreshes the UI and the reminder/widget schedule.
    fn commit(&mut self) {
        let saved = self.storage.save_state(&self.st).and_then(|()| match &self.minor {
            Some((_, st)) => self.storage.save_minor_state(st),
            None => Ok(()),
        });
        if let Err(e) = saved {
            self.toast(&format!("Could not save: {e}"));
        }
        self.refresh();
        self.write_schedule();
    }

    /// Saves the DSA log and refreshes the UI.
    fn commit_dsa(&mut self) {
        if let Err(e) = self.storage.save_dsa(&self.dsa) {
            self.toast(&format!("Could not save: {e}"));
        }
        self.refresh();
    }

    fn write_schedule(&mut self) {
        let minor = self.minor.as_ref().map(|(rm, st)| (rm, st));
        let schedule = vm::schedule_json(&self.rm, &self.st, minor, platform::today());
        if schedule != self.last_schedule {
            if self.storage.write_file("schedule.json", &schedule).is_ok() {
                self.platform.sync_schedule();
            }
            self.last_schedule = schedule;
        }
    }

    fn toast(&self, text: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        store.set_toast_text(text.into());
        store.set_toast_visible(true);
        let weak = self.ui.clone();
        // Starting the timer again replaces any earlier countdown.
        self.toast_timer.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(2600), move || {
            if let Some(ui) = weak.upgrade() {
                ui.global::<Store>().set_toast_visible(false);
            }
        });
    }

    fn celebrate(&self, title: &str, text: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        store.set_celebrate_title(title.into());
        store.set_celebrate_text(text.into());
        store.set_celebrate_tick(store.get_celebrate_tick() + 1);
        store.set_celebrating(true);
        let weak = self.ui.clone();
        self.celebrate_timer.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(3200), move || {
            if let Some(ui) = weak.upgrade() {
                ui.global::<Store>().set_celebrating(false);
            }
        });
    }

    fn plan(&self) -> Plan<'_> {
        Plan::new(&self.rm, &self.st, platform::today())
    }

    /// The minor roadmap and its progress when `minor` is true and one is
    /// running, otherwise the major one.
    fn track(&self, minor: bool) -> (&Roadmap, &State) {
        match &self.minor {
            Some((rm, st)) if minor => (rm, st),
            _ => (&self.rm, &self.st),
        }
    }

    fn track_mut(&mut self, minor: bool) -> (&Roadmap, &mut State) {
        match &mut self.minor {
            Some((rm, st)) if minor => (rm, st),
            _ => (&self.rm, &mut self.st),
        }
    }

    fn track_plan(&self, minor: bool) -> Plan<'_> {
        let (rm, st) = self.track(minor);
        Plan::new(rm, st, platform::today())
    }

    // ---- timer ----

    fn timer_text(st: &State) -> String {
        let secs = st.timer_started.map(|t| (platform::now_secs() - t).max(0)).unwrap_or(0);
        if secs >= 3600 {
            format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
        } else {
            format!("{:02}:{:02}", secs / 60, secs % 60)
        }
    }

    fn update_timer_text(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        store.set_timer_text(Self::timer_text(&self.st).into());
        if let Some((_, st)) = &self.minor {
            store.set_minor_timer_text(Self::timer_text(st).into());
        }
    }

    /// The one-second tick only runs while something needs it.
    fn update_ticker(&mut self) {
        let now = platform::now_secs();
        let timing = self.st.timer_started.is_some() || self.minor.as_ref().is_some_and(|(_, st)| st.timer_started.is_some());
        let needed = timing || self.awaiting_import_until > now || self.awaiting_login_until > now;
        if needed && !self.ticker.running() {
            self.ticker.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(1), || with_app(|app| app.tick()));
        } else if !needed && self.ticker.running() {
            self.ticker.stop();
        }
    }

    fn tick(&mut self) {
        self.update_timer_text();
        if self.awaiting_import_until > 0 {
            self.check_import();
        }
        if self.awaiting_login_until > 0 {
            self.check_login();
        }
        if platform::today() != self.last_day {
            self.refresh();
            self.write_schedule();
        }
        self.update_ticker();
    }

    /// Stops a running focus timer and logs its time on its own roadmap.
    /// Returns what to tell the user, or nothing if it was not running.
    fn stop_timer(&mut self, minor: bool) -> Option<String> {
        if minor && self.minor.is_none() {
            return None;
        }
        let (_, st) = self.track_mut(minor);
        let started = st.timer_started.take()?;
        // A forgotten timer is capped rather than logging a whole day.
        let secs = (platform::now_secs() - started).clamp(0, 6 * 3600);
        let minutes = ((secs + 30) / 60) as u32;
        if minutes > 0 {
            st.add_minutes(platform::today(), minutes);
            Some(format!("Logged {}", vm::fmt_minutes(minutes)))
        } else {
            Some("Under a minute, nothing logged".to_string())
        }
    }

    /// Starts or stops the focus timer of the major (or the minor) roadmap.
    /// One runs at a time: starting one stops the other and logs its time.
    fn toggle_timer(&mut self, minor: bool) {
        if minor && self.minor.is_none() {
            return;
        }
        match self.stop_timer(minor) {
            Some(message) => self.toast(&message),
            None => {
                if let Some(message) = self.stop_timer(!minor) {
                    self.toast(&message);
                }
                self.track_mut(minor).1.timer_started = Some(platform::now_secs());
            }
        }
        self.commit();
    }

    // ---- week content ----

    /// Opens a week page of the major roadmap, or of the minor one.
    fn open_week(&mut self, minor: bool, n: u32) {
        let minor = minor && self.minor.is_some();
        if self.track(minor).0.week(n).is_none() {
            return;
        }
        self.detail_minor = minor;
        self.detail_week = n;
        if self.github_state != 1 {
            self.github_state = 0;
            self.github_message.clear();
        }
        self.refresh();
        if let Some(ui) = self.ui.upgrade() {
            let nav = ui.global::<Nav>();
            nav.set_open_tick(nav.get_open_tick() + 1);
            nav.set_page(1);
        }
    }

    /// Runs a change to one week and celebrates if it completed the week.
    fn change_week(&mut self, minor: bool, n: u32, change: impl FnOnce(&mut State)) {
        let was_complete = self.track_plan(minor).week_complete(n);
        change(self.track_mut(minor).1);
        let now_complete = self.track_plan(minor).week_complete(n);
        if now_complete && !was_complete {
            self.celebrate(&format!("Week {n} complete"), "Every topic ticked, built and pushed.");
        }
        self.commit();
    }

    fn toggle_topic(&mut self, minor: bool, key: &str) {
        let Some(n) = key.strip_prefix('w').and_then(|k| k.split('.').next()).and_then(|k| k.parse::<u32>().ok()) else { return };
        let today = platform::today();
        let key = key.to_string();
        self.change_week(minor, n, |st| {
            if st.topics.remove(&key).is_none() {
                st.topics.insert(key, today);
            }
        });
    }

    fn toggle_build(&mut self, minor: bool, n: u32) {
        let today = platform::today();
        self.change_week(minor, n, |st| {
            if st.builds.remove(&n).is_none() {
                st.builds.insert(n, today);
            }
        });
    }

    fn set_ship(&mut self, minor: bool, n: u32, url: &str) {
        let mut url = url.trim().to_string();
        if url.is_empty() {
            self.track_mut(minor).1.ships.remove(&n);
            self.commit();
            return;
        }
        if !url.starts_with("http://") && !url.starts_with("https://") {
            url = format!("https://{url}");
        }
        let was_shipped = self.track_plan(minor).is_shipped(n);
        let was_complete = self.track_plan(minor).week_complete(n);
        self.track_mut(minor).1.ships.insert(n, Ship { url, date: Some(platform::today()) });
        if !was_shipped {
            let plan = self.track_plan(minor);
            let streak = plan.streak();
            let title = if plan.week_complete(n) && !was_complete { format!("Week {n} complete") } else { format!("Week {n} pushed") };
            let text = if streak > 1 { format!("{streak} weeks in a row.") } else { "The week ends with something on GitHub.".to_string() };
            self.celebrate(&title, &text);
        }
        self.github_message.clear();
        self.commit();
    }

    fn set_note(&mut self, minor: bool, n: u32, text: &str) {
        let text = text.trim();
        let (_, st) = self.track_mut(minor);
        if text.is_empty() {
            st.notes.remove(&n);
        } else {
            st.notes.insert(n, text.to_string());
        }
        self.commit();
    }

    fn defer_week(&mut self, minor: bool, n: u32) {
        let (rm, st) = self.track_mut(minor);
        if plan::defer_week(rm, st, n) {
            self.toast(&format!("Week {n} moved to the end"));
        }
        self.commit();
    }

    fn undefer_week(&mut self, minor: bool, n: u32) {
        plan::undefer_week(self.track_mut(minor).1, n);
        self.toast(&format!("Week {n} is back in order"));
        self.commit();
    }

    // ---- projects ----

    /// Ticks a project step on the roadmap the Roadmap tab shows.
    fn toggle_stage(&mut self, id: &str, stage: usize) {
        let minor = self.show_minor;
        let (rm, st) = self.track(minor);
        let before = vm::projects_finished(rm, st);
        let (rm, st) = self.track_mut(minor);
        st.toggle_stage(id, stage, rm.project_stages.len());
        let (rm, st) = self.track(minor);
        let after = vm::projects_finished(rm, st);
        if after > before {
            let title = rm.projects.iter().find(|p| p.id == id).map(|p| p.title.clone()).unwrap_or_default();
            let text = format!("{title}: {after} of {} done.", rm.projects.len());
            self.celebrate("Project finished", &text);
        }
        self.commit();
    }

    /// The Roadmap tab switches between the major and the minor roadmap.
    fn set_side(&mut self, minor: bool) {
        self.show_minor = minor && self.minor.is_some();
        self.refresh();
    }

    // ---- outreach ----

    fn add_outreach(&mut self, name: &str, channel: &str, note: &str, deadline: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let today = platform::today();
        let (deadline, bad_deadline) = match state::parse_deadline(deadline, today) {
            Ok(date) => (date, None),
            Err(message) => (None, Some(message)),
        };
        let id = self.st.next_outreach_id.max(1);
        self.st.next_outreach_id = id + 1;
        self.st.outreach.push(Outreach {
            id,
            name: name.to_string(),
            channel: channel.to_string(),
            note: note.trim().to_string(),
            status: 0,
            date: Some(today),
            deadline,
        });
        let sent = self.st.outreach_sent() as u32;
        let cfg = &self.rm.outreach;
        let one = vm::capitalise(&cfg.unit_singular());
        let target = cfg.target;
        if let Some(message) = bad_deadline {
            self.toast(&format!("{message}. Saved without a deadline."));
        } else if target > 0 && sent == target {
            self.celebrate(&format!("{target} {} sent", cfg.unit), &format!("{} target reached. Keep the habit going.", cfg.tab));
        } else if target > 0 {
            self.toast(&format!("{one} {sent} of {target} logged"));
        } else {
            self.toast(&format!("{one} logged"));
        }
        self.commit();
    }

    fn set_outreach_deadline(&mut self, id: u32, text: &str) {
        match state::parse_deadline(text, platform::today()) {
            Ok(date) => {
                if let Some(o) = self.st.outreach.iter_mut().find(|o| o.id == id) {
                    o.deadline = date;
                }
                self.commit();
            }
            Err(message) => self.toast(&format!("{message}. Try 4 Dec or 2026-12-04.")),
        }
    }

    fn set_outreach_status(&mut self, id: u32, status: u8) {
        let had_client = self.st.has_client();
        if let Some(o) = self.st.outreach.iter_mut().find(|o| o.id == id) {
            o.status = status.min(4);
        }
        if !had_client && self.st.has_client() {
            self.celebrate_goal();
        }
        self.commit();
    }

    fn delete_outreach(&mut self, id: u32) {
        self.st.outreach.retain(|o| o.id != id);
        self.commit();
    }

    fn toggle_client(&mut self) {
        let had_client = self.st.has_client();
        if self.st.client_won {
            self.st.client_won = false;
        } else if had_client {
            let won = self.rm.outreach.status_names()[3].clone();
            self.toast(&format!("Already counted from {} marked {won}", self.rm.outreach.unit_with_article()));
        } else {
            self.st.client_won = true;
            self.celebrate_goal();
        }
        self.commit();
    }

    /// The tracker's goal was just reached.
    fn celebrate_goal(&self) {
        let cfg = &self.rm.outreach;
        self.celebrate(&cfg.goal, &format!("That was {}", vm::lower_first(&cfg.goal_done)));
    }

    // ---- time ----

    fn log_minutes(&mut self, minutes: u32) {
        self.st.add_minutes(platform::today(), minutes);
        self.toast(&format!("Logged {}", vm::fmt_minutes(minutes)));
        self.commit();
    }

    fn undo_log(&mut self) {
        if let Some(minutes) = self.st.undo_last_minutes(platform::today()) {
            self.toast(&format!("Removed {}", vm::fmt_minutes(minutes)));
        }
        self.commit();
    }

    // ---- checkpoints ----

    fn toggle_check(&mut self, key: &str) {
        if !self.st.checks.remove(key) {
            self.st.checks.insert(key.to_string());
        }
        self.commit();
    }

    fn rate_explain(&mut self, key: &str, rating: u8) {
        self.st.explain.insert(key.to_string(), rating.min(2));
        self.commit();
    }

    fn toggle_profile(&mut self, key: &str) {
        if let Ok(i) = key.parse::<usize>() {
            if !self.st.profiles.remove(&i) {
                self.st.profiles.insert(i);
            }
        }
        self.commit();
    }

    // ---- plan settings ----

    fn choose_start(&mut self, option: i64) {
        let monday = plan::monday_of(platform::today());
        self.st.start = Some(monday + chrono::Duration::days(7 * option.clamp(0, 8)));
        self.commit();
    }

    fn shift_start(&mut self, weeks: i64) {
        if let Some(start) = self.st.start {
            self.st.start = Some(start + chrono::Duration::days(7 * weeks));
            self.commit();
        }
    }

    /// Exam mode pauses the minor roadmap too.
    fn set_exam_mode(&mut self, on: bool) {
        let today = platform::today();
        plan::set_exam_mode(&self.rm, &mut self.st, today, on);
        if let Some((rm, st)) = &mut self.minor {
            plan::set_exam_mode(rm, st, today, on);
        }
        self.toast(if on { "Exam mode on. The plan is paused." } else { "Welcome back. The plan resumes this week." });
        self.commit();
    }

    fn add_catchup(&mut self) {
        if plan::add_catchup_week(&self.rm, &mut self.st, platform::today()) {
            self.toast("One more week on this plan week");
        }
        self.commit();
    }

    fn remove_catchup(&mut self) {
        plan::remove_catchup_week(&self.rm, &mut self.st, platform::today());
        self.commit();
    }

    fn set_reminders(&mut self, on: bool) {
        self.st.settings.reminders = on;
        if on {
            self.platform.request_notifications();
            if !self.platform.is_native() {
                self.toast("Reminders only fire on the phone build");
            }
        }
        self.commit();
    }

    fn shift_reminder(&mut self, minutes: i32) {
        let total = (self.st.settings.hour as i32 * 60 + self.st.settings.minute as i32 + minutes).rem_euclid(24 * 60);
        self.st.settings.hour = (total / 60) as u32;
        self.st.settings.minute = (total % 60) as u32;
        self.commit();
    }

    // ---- GitHub ----

    fn set_github_user(&mut self, input: &str) {
        let user = github::clean_user(input);
        if user.is_empty() {
            self.st.settings.github_user.clear();
            self.hits.clear();
            self.commit();
            return;
        }
        if !github::valid_user(&user) {
            self.toast("That does not look like a GitHub username");
            return;
        }
        self.st.settings.github_user = user;
        self.commit();
        self.check_github(true);
    }

    fn check_github(&mut self, announce: bool) {
        let user = self.st.settings.github_user.clone();
        if user.is_empty() || self.github_state == 1 {
            return;
        }
        self.github_state = 1;
        self.github_message.clear();
        self.last_github_check = platform::now_secs();
        self.refresh();
        std::thread::spawn(move || {
            let result = github::fetch_recent(&user);
            let _ = slint::invoke_from_event_loop(move || with_app(|app| app.github_done(result, announce)));
        });
    }

    fn github_done(&mut self, result: Result<Vec<RepoPush>, String>, announce: bool) {
        match result {
            Ok(hits) => {
                self.hits = hits;
                self.github_state = 2;
                let plan = self.plan();
                let recent = vm::hits_this_week(&plan, &self.hits).len();
                self.github_message = if self.hits.is_empty() {
                    "No public repositories with pushes found.".to_string()
                } else if recent == 0 {
                    "Nothing pushed this week yet. Your latest repos:".to_string()
                } else {
                    "Pick the repo that holds this week's work:".to_string()
                };
                if announce && recent > 0 {
                    self.toast("Found a push from this week");
                }
            }
            Err(message) => {
                self.github_state = 3;
                self.github_message = message;
            }
        }
        self.refresh();
    }

    /// Looks for this week's push at most every few hours, and only if needed.
    fn auto_check_github(&mut self) {
        let plan = self.plan();
        let needs = plan.focus_week().is_some_and(|w| w.week.ship && !plan.is_shipped(w.week.n));
        if needs && !self.st.settings.github_user.is_empty() && platform::now_secs() - self.last_github_check > 3 * 3600 {
            self.check_github(false);
        }
    }

    // ---- DSA ----

    fn select_sheet(&mut self, id: &str) {
        if Catalog::bundled().sheet(id).is_some() {
            self.dsa.active_sheet = id.to_string();
            self.commit_dsa();
        }
    }

    fn toggle_section(&mut self, key: &str) {
        let sheet = self.dsa.active_sheet.as_str();
        let valid = key
            .strip_prefix(sheet)
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|i| i.parse::<usize>().ok())
            .is_some_and(|i| Catalog::bundled().sheet(sheet).is_some_and(|s| i < s.sections.len()));
        if valid {
            self.dsa.toggle_section(key);
            self.commit_dsa();
        }
    }

    /// Ticks a problem by hand, or takes the tick away.
    fn toggle_solved(&mut self, slug: &str) {
        let catalog = Catalog::bundled();
        if catalog.problem(slug).is_none() {
            return;
        }
        let today = platform::today();
        let sheet = catalog.sheet(&self.dsa.active_sheet);
        let sheet_before = sheet.map(|s| self.dsa.sheet_progress(catalog, s).all.done);
        let section = sheet.and_then(|s| s.sections.iter().find(|sec| sec.problems.iter().any(|p| p == slug)));
        let section_before = section.map(|sec| self.dsa.section_progress(catalog, sec).all.done);
        let first_today = self.dsa.solved_on(today) == 0;
        let was_synced = self.dsa.solved.get(slug).is_some_and(|x| x.source == dsa::Source::Sync);

        let solved = self.dsa.toggle_manual(slug, today);
        if !solved {
            if was_synced {
                self.toast("LeetCode shows this as solved, so a sync ticks it again");
            }
        } else if let (Some(sheet), Some(before)) = (sheet, sheet_before) {
            let after = self.dsa.sheet_progress(catalog, sheet).all;
            let section_done = section.zip(section_before).filter(|(sec, before)| {
                let p = self.dsa.section_progress(catalog, sec).all;
                p.done == p.total && *before < p.total
            });
            if after.done == after.total && before < after.total {
                self.celebrate(&format!("{} complete", sheet.title), &format!("All {} problems solved.", after.total));
            } else if let Some((sec, _)) = section_done {
                self.celebrate(&format!("{} done", sec.title), "Every problem in this pattern is solved.");
            } else if first_today {
                self.celebrate_first_solve();
            }
        }
        self.commit_dsa();
    }

    fn celebrate_first_solve(&self) {
        let streak = self.dsa.daily_streak(platform::today());
        let text = if streak > 1 { format!("{streak} days in a row.") } else { "The streak starts today.".to_string() };
        self.celebrate("Solved one today", &text);
    }

    /// Starts over from today: no solves, and the fresh-start date moves.
    fn reset_dsa(&mut self) {
        let mut fresh = DsaState::new(platform::today());
        fresh.active_sheet = self.dsa.active_sheet.clone();
        fresh.leetcode = self.dsa.leetcode.clone();
        fresh.leetcode.last_sync = 0;
        fresh.leetcode.last_error.clear();
        self.dsa = fresh;
        self.toast("DSA log cleared. Counting from today");
        self.commit_dsa();
        self.last_lc_attempt = 0;
        self.auto_sync_leetcode();
    }

    // ---- LeetCode ----

    fn leetcode_login(&mut self) {
        // Start from a clean web view, so an expired login is not picked up again.
        self.platform.clear_leetcode_cookies();
        if let Some(message) = self.platform.start_leetcode_login() {
            self.toast(&message);
        }
        self.awaiting_login_until = platform::now_secs() + 300;
        self.check_login();
        self.update_ticker();
    }

    /// Picks up the cookies the login screen left behind and keeps them where only this app can read them.
    fn check_login(&mut self) {
        if platform::now_secs() > self.awaiting_login_until {
            self.awaiting_login_until = 0;
        }
        let Some(text) = self.storage.take_file(leetcode::PENDING_FILE) else { return };
        self.awaiting_login_until = 0;
        match leetcode::Session::parse(&text) {
            Some(session) => match leetcode::save_session(self.storage.dir(), &session) {
                Ok(()) => {
                    self.lc_logged_in = true;
                    self.dsa.leetcode.last_error.clear();
                    self.toast("Logged in to LeetCode");
                    self.last_lc_attempt = 0;
                    self.sync_leetcode(true);
                }
                Err(_) => self.toast("Could not save the LeetCode login"),
            },
            None => self.toast("The LeetCode login did not finish"),
        }
        self.update_ticker();
    }

    fn leetcode_logout(&mut self) {
        leetcode::delete_session(self.storage.dir());
        self.platform.clear_leetcode_cookies();
        self.lc_logged_in = false;
        self.dsa.leetcode = dsa::LeetCode::default();
        self.toast("Logged out of LeetCode");
        self.commit_dsa();
    }

    /// At most one sync every 10 minutes unless the user asks for it.
    fn auto_sync_leetcode(&mut self) {
        if platform::now_secs() - self.last_lc_attempt >= 600 {
            self.sync_leetcode(false);
        }
    }

    fn sync_leetcode(&mut self, manual: bool) {
        if self.lc_syncing {
            return;
        }
        let session = leetcode::load_session(self.storage.dir());
        self.lc_logged_in = session.is_some();
        let username = self.dsa.leetcode.username.clone();
        if session.is_none() && username.is_empty() {
            if manual {
                self.toast("Log in to LeetCode first");
            }
            return;
        }
        self.lc_syncing = true;
        self.last_lc_attempt = platform::now_secs();
        self.refresh();
        let offset = platform::utc_offset_secs();
        let baseline_ts = leetcode::local_midnight(self.dsa.baseline, offset);
        std::thread::spawn(move || {
            let live = leetcode::Live::new(session);
            let result = leetcode::sync(&live, &username, baseline_ts, offset);
            let _ = slint::invoke_from_event_loop(move || with_app(|app| app.leetcode_done(result, manual)));
        });
    }

    fn leetcode_done(&mut self, result: Result<leetcode::Outcome, String>, manual: bool) {
        self.lc_syncing = false;
        let today = platform::today();
        let first_today = self.dsa.solved_on(today) == 0;
        match result {
            Ok(outcome) => {
                let lc = &mut self.dsa.leetcode;
                if !outcome.username.is_empty() {
                    lc.username = outcome.username;
                }
                lc.last_sync = platform::now_secs();
                lc.last_error.clear();
                lc.partial = outcome.partial;
                if let Some(totals) = outcome.lifetime {
                    lc.lifetime = totals;
                }
                let added = self.dsa.merge_sync(outcome.found.into_iter().map(|(slug, f)| (slug, f.date, f.title)));
                if added > 0 && first_today && self.dsa.solved_on(today) > 0 {
                    self.celebrate_first_solve();
                } else if added > 0 {
                    self.toast(&if added == 1 { "1 new problem from LeetCode".to_string() } else { format!("{added} new problems from LeetCode") });
                } else if manual {
                    self.toast(if outcome.note.is_empty() { "Already up to date" } else { &outcome.note });
                }
            }
            Err(message) => {
                if manual {
                    self.toast(&message);
                }
                self.dsa.leetcode.last_error = message;
            }
        }
        self.commit_dsa();
    }

    // ---- backup, import, other roadmaps ----

    fn export_backup(&mut self) {
        let name = format!("roadmap-backup-{}.json", platform::today().format("%Y-%m-%d"));
        let minor = self.minor.as_ref().map(|(rm, st)| (rm, st));
        match self.storage.write_file(&name, &state::make_backup(&self.rm, &self.st, &self.dsa, minor)) {
            Ok(path) => {
                if let Some(message) = self.platform.export_file(&path, &name) {
                    self.toast(&message);
                }
            }
            Err(e) => self.toast(&format!("Could not write the backup: {e}")),
        }
    }

    fn import_file(&mut self) {
        self.awaiting_import_until = platform::now_secs() + 300;
        if let Some(message) = self.platform.pick_import() {
            self.toast(&message);
        }
        self.check_import();
        self.update_ticker();
    }

    /// Picks up a file handed over by the platform's file picker.
    fn check_import(&mut self) {
        if platform::now_secs() > self.awaiting_import_until {
            self.awaiting_import_until = 0;
        }
        if let Some(message) = self.storage.take_file("import_error.txt") {
            self.awaiting_import_until = 0;
            self.toast(message.trim());
            return;
        }
        let Some(text) = self.storage.take_file("import_pending.json") else { return };
        self.awaiting_import_until = 0;
        let Some(ui) = self.ui.upgrade() else { return };
        let nav = ui.global::<Nav>();
        match state::parse_import(&text) {
            Ok(Imported::Backup(backup)) => {
                let title = backup.roadmap.title.clone();
                let with_dsa = if backup.dsa.is_some() { " and the DSA log" } else { "" };
                let with_minor = match &backup.minor {
                    Some(minor) => format!(" It also runs \"{}\" as your minor roadmap.", minor.roadmap.title),
                    None => String::new(),
                };
                self.pending_import = Some(Imported::Backup(backup));
                nav.invoke_confirm(
                    1,
                    "Restore this backup?".into(),
                    format!("It replaces the current progress{with_dsa} with the backup of \"{title}\".{with_minor}").into(),
                    "Restore".into(),
                );
            }
            Ok(Imported::Roadmap(json)) => {
                let Ok(rm) = Roadmap::parse(&json) else { return };
                let text = if !rm.is_minor() {
                    "The current roadmap pauses and carries on where it stopped if you come back to it.".to_string()
                } else if let Some((current, _)) = &self.minor {
                    format!("It is a minor roadmap and runs next to your major one. \"{}\" pauses until you come back to it.", current.title)
                } else {
                    "It is a minor roadmap and runs next to your major one, which carries on as it is.".to_string()
                };
                self.pending_import = Some(Imported::Roadmap(json));
                nav.invoke_confirm(2, format!("Load \"{}\"?", rm.title).into(), text.into(), "Load".into());
            }
            Err(message) => self.toast(&message),
        }
    }

    /// Loads a roadmap definition (and, for a backup, its progress), setting the current one aside.
    /// A minor roadmap takes the minor's place and leaves the major one alone.
    fn switch_roadmap(&mut self, json: &str, restored: Option<State>) {
        if Roadmap::parse(json).is_ok_and(|rm| rm.is_minor()) {
            // The minor it replaces keeps the time of a running timer.
            let _ = self.stop_timer(true);
            let current = self.minor.as_ref().map(|(_, st)| st);
            let result = self.storage.start_minor(current, json, platform::today());
            return self.finish_minor(result, restored);
        }
        let result = self.storage.switch_roadmap(&self.st, json, platform::today());
        self.finish_switch(result, restored);
    }

    fn finish_minor(&mut self, result: Result<(Roadmap, State), String>, restored: Option<State>) {
        match result {
            Ok((rm, st)) => {
                let title = rm.title.clone();
                self.minor = Some((rm, restored.unwrap_or(st)));
                self.detail_week = 0;
                self.toast(&format!("\"{title}\" runs as your minor roadmap"));
                self.commit();
            }
            Err(message) => self.toast(&message),
        }
    }

    /// Asks before running a minor roadmap (in place of the one running now).
    fn ask_minor(&mut self, target: &Roadmap) {
        let Some(ui) = self.ui.upgrade() else { return };
        let today = platform::today();
        let mut text = format!("It runs next to \"{}\", which carries on as it is.", self.rm.title);
        if let Some((current, st)) = &self.minor {
            match vm::resume_week(current, &st.paused(today), today).filter(|_| st.is_running(today)) {
                Some(n) => text.push_str(&format!(" \"{}\" pauses at Week {n} and resumes there when you come back.", current.title)),
                None => text.push_str(&format!(" Progress on \"{}\" is kept.", current.title)),
            }
        }
        match self.storage.archived_state(&target.id).filter(|st| st.start.is_some()) {
            Some(st) => {
                if let Some(n) = vm::resume_week(target, &st, today) {
                    text.push_str(&format!(" \"{}\" carries on at Week {n}.", target.title));
                }
            }
            None => {
                let start = plan::default_start(today);
                let when = if start <= today { "this week".to_string() } else { format!("on Monday {}", vm::fmt_short(start)) };
                text.push_str(&format!(" Week 1 starts {when}."));
            }
        }
        self.pending_minor = Some(target.id.clone());
        ui.global::<Nav>().invoke_confirm(5, format!("Run \"{}\" as your minor?", target.title).into(), text.into(), "Run it".into());
    }

    /// Asks before stopping the minor roadmap.
    fn ask_stop_minor(&mut self) {
        let Some((rm, st)) = &self.minor else { return };
        let Some(ui) = self.ui.upgrade() else { return };
        let today = platform::today();
        let text = match vm::resume_week(rm, &st.paused(today), today).filter(|_| st.is_running(today)) {
            Some(n) => format!("It pauses at Week {n} and resumes there if you run it again. Your major roadmap carries on as it is."),
            None => "Its progress is kept. Your major roadmap carries on as it is.".to_string(),
        };
        ui.global::<Nav>().invoke_confirm(6, format!("Stop \"{}\"?", rm.title).into(), text.into(), "Stop".into());
    }

    fn stop_minor(&mut self) {
        // A running timer keeps its time.
        let _ = self.stop_timer(true);
        let Some((rm, st)) = self.minor.take() else { return };
        match self.storage.stop_minor(&st, platform::today()) {
            Ok(()) => {
                if self.detail_minor {
                    self.detail_week = 0;
                }
                self.toast(&format!("\"{}\" stopped", rm.title));
                self.commit();
            }
            Err(message) => {
                self.minor = Some((rm, st));
                self.toast(&message);
            }
        }
    }

    fn finish_switch(&mut self, result: Result<(Roadmap, State), String>, restored: Option<State>) {
        match result {
            Ok((rm, st)) => {
                self.rm = rm;
                self.st = restored.unwrap_or(st);
                self.detail_week = 0;
                self.hits.clear();
                if let Some(ui) = self.ui.upgrade() {
                    let nav = ui.global::<Nav>();
                    nav.set_page(0);
                    nav.set_tab(0);
                }
                self.toast(&format!("Switched to \"{}\"", self.rm.title));
                self.commit();
            }
            Err(message) => self.toast(&message),
        }
    }

    /// Switches without asking, for the screenshot tour.
    #[cfg(not(target_os = "android"))]
    fn shot_switch(&mut self, id: &str) {
        if self.storage.library().iter().any(|r| r.id == id && r.is_minor()) {
            let _ = self.stop_timer(true);
            let current = self.minor.as_ref().map(|(_, st)| st);
            let result = self.storage.set_minor(current, id, platform::today());
            return self.finish_minor(result, None);
        }
        let result = self.storage.switch_to(&self.st, id, platform::today());
        self.finish_switch(result, None);
    }

    /// A roadmap was tapped in the list: ask before setting the current one aside.
    fn ask_switch(&mut self, id: &str) {
        if id == self.rm.id {
            return;
        }
        let Some(target) = self.storage.library().into_iter().find(|r| r.id == id) else { return };
        if target.is_minor() {
            if self.minor.as_ref().is_some_and(|(rm, _)| rm.id == id) {
                return self.ask_stop_minor();
            }
            return self.ask_minor(&target);
        }
        let Some(ui) = self.ui.upgrade() else { return };
        let today = platform::today();
        let mut text = match vm::resume_week(&self.rm, &self.st.paused(today), today).filter(|_| self.st.is_running(today)) {
            Some(n) => format!("\"{}\" pauses at Week {n} and resumes there when you come back.", self.rm.title),
            None => format!("Progress on \"{}\" is kept.", self.rm.title),
        };
        match self.storage.archived_state(id).filter(|st| st.start.is_some()) {
            Some(st) => {
                if let Some(n) = vm::resume_week(&target, &st, today) {
                    text.push_str(&format!(" \"{}\" carries on at Week {n}.", target.title));
                }
            }
            None => text.push_str(&format!(" \"{}\" starts fresh.", target.title)),
        }
        self.pending_switch = Some(id.to_string());
        ui.global::<Nav>().invoke_confirm(3, format!("Switch to \"{}\"?", target.title).into(), text.into(), "Switch".into());
    }

    fn confirm_accepted(&mut self, kind: i32) {
        match (kind, self.pending_import.take()) {
            (0, _) => {
                let settings = self.st.settings.clone();
                self.st = State::fresh(&self.rm);
                self.st.settings = settings;
                self.detail_week = 0;
                if let Some(ui) = self.ui.upgrade() {
                    let nav = ui.global::<Nav>();
                    nav.set_page(0);
                    nav.set_tab(0);
                }
                self.commit();
            }
            (1, Some(Imported::Backup(backup))) => {
                let json = serde_json::to_string(&backup.roadmap).unwrap_or_default();
                let backup = *backup;
                self.switch_roadmap(&json, Some(backup.state));
                if let Some(minor) = backup.minor {
                    let json = serde_json::to_string(&minor.roadmap).unwrap_or_default();
                    self.switch_roadmap(&json, Some(minor.state));
                }
                // The DSA log comes back too, but the account on this phone stays as it is.
                if let Some(mut dsa) = backup.dsa {
                    dsa.leetcode = self.dsa.leetcode.clone();
                    self.dsa = dsa;
                    self.commit_dsa();
                }
            }
            (4, _) => self.reset_dsa(),
            (2, Some(Imported::Roadmap(json))) => self.switch_roadmap(&json, None),
            (3, _) => {
                if let Some(id) = self.pending_switch.take() {
                    let result = self.storage.switch_to(&self.st, &id, platform::today());
                    self.finish_switch(result, None);
                }
            }
            (5, _) => {
                if let Some(id) = self.pending_minor.take() {
                    // The minor it replaces keeps the time of a running timer.
                    let _ = self.stop_timer(true);
                    let current = self.minor.as_ref().map(|(_, st)| st);
                    let result = self.storage.set_minor(current, &id, platform::today());
                    self.finish_minor(result, None);
                }
            }
            (6, _) => self.stop_minor(),
            _ => {}
        }
    }

    /// Called when the app comes back to the foreground.
    fn resumed(&mut self) {
        self.platform.refresh_clock();
        self.refresh();
        self.write_schedule();
        self.check_import();
        self.check_login();
        self.auto_check_github();
        self.auto_sync_leetcode();
    }
}

fn wire(ui: &AppWindow) {
    let store = ui.global::<Store>();
    store.on_choose_start(|i| with_app(|a| a.choose_start(i as i64)));
    store.on_shift_start(|w| with_app(|a| a.shift_start(w as i64)));
    // Today acts on the major roadmap, the minor card on the minor one, the
    // Roadmap tab on the one it shows, and the week page on the one it belongs to.
    store.on_open_week(|n| with_app(|a| a.open_week(false, n.max(0) as u32)));
    store.on_open_shown_week(|n| with_app(|a| a.open_week(a.show_minor, n.max(0) as u32)));
    store.on_open_minor_week(|n| with_app(|a| a.open_week(true, n.max(0) as u32)));
    store.on_toggle_topic(|key| with_app(|a| a.toggle_topic(a.detail_minor, &key)));
    store.on_toggle_minor_topic(|key| with_app(|a| a.toggle_topic(true, &key)));
    store.on_toggle_build(|n| with_app(|a| a.toggle_build(a.detail_minor, n.max(0) as u32)));
    store.on_set_ship(|n, url| with_app(|a| a.set_ship(a.detail_minor, n.max(0) as u32, &url)));
    store.on_set_major_ship(|n, url| with_app(|a| a.set_ship(false, n.max(0) as u32, &url)));
    store.on_set_note(|n, text| with_app(|a| a.set_note(a.detail_minor, n.max(0) as u32, &text)));
    store.on_defer_week(|n| with_app(|a| a.defer_week(a.detail_minor, n.max(0) as u32)));
    store.on_defer_major_week(|n| with_app(|a| a.defer_week(false, n.max(0) as u32)));
    store.on_undefer_week(|n| with_app(|a| a.undefer_week(a.detail_minor, n.max(0) as u32)));
    store.on_set_side(|minor| with_app(|a| a.set_side(minor)));
    store.on_toggle_stage(|id, stage| with_app(|a| a.toggle_stage(&id, stage.max(0) as usize)));
    store.on_add_outreach(|name, channel, note, deadline| with_app(|a| a.add_outreach(&name, &channel, &note, &deadline)));
    store.on_set_outreach_deadline(|id, text| with_app(|a| a.set_outreach_deadline(id.max(0) as u32, &text)));
    store.on_set_outreach_status(|id, status| with_app(|a| a.set_outreach_status(id.max(0) as u32, status.clamp(0, 4) as u8)));
    store.on_delete_outreach(|id| with_app(|a| a.delete_outreach(id.max(0) as u32)));
    store.on_log_minutes(|m| with_app(|a| a.log_minutes(m.clamp(0, 24 * 60) as u32)));
    store.on_undo_log(|| with_app(|a| a.undo_log()));
    store.on_toggle_timer(|| with_app(|a| a.toggle_timer(false)));
    store.on_toggle_minor_timer(|| with_app(|a| a.toggle_timer(true)));
    store.on_stop_minor(|| with_app(|a| a.ask_stop_minor()));
    store.on_toggle_check(|key| with_app(|a| a.toggle_check(&key)));
    store.on_rate_explain(|key, rating| with_app(|a| a.rate_explain(&key, rating.clamp(0, 2) as u8)));
    store.on_toggle_profile(|key| with_app(|a| a.toggle_profile(&key)));
    store.on_toggle_client(|| with_app(|a| a.toggle_client()));
    store.on_set_exam_mode(|on| with_app(|a| a.set_exam_mode(on)));
    store.on_add_catchup(|| with_app(|a| a.add_catchup()));
    store.on_remove_catchup(|| with_app(|a| a.remove_catchup()));
    store.on_set_reminders(|on| with_app(|a| a.set_reminders(on)));
    store.on_shift_reminder(|m| with_app(|a| a.shift_reminder(m)));
    store.on_set_github_user(|user| with_app(|a| a.set_github_user(&user)));
    store.on_check_github(|| with_app(|a| a.check_github(true)));
    store.on_export_backup(|| with_app(|a| a.export_backup()));
    store.on_import_file(|| with_app(|a| a.import_file()));
    store.on_confirm_accepted(|kind| with_app(|a| a.confirm_accepted(kind)));
    store.on_open_url(|url| with_app(|a| a.platform.open_url(&url)));
    store.on_switch_roadmap(|id| with_app(|a| a.ask_switch(&id)));
    store.on_select_sheet(|id| with_app(|a| a.select_sheet(&id)));
    store.on_toggle_section(|key| with_app(|a| a.toggle_section(&key)));
    store.on_toggle_solved(|slug| with_app(|a| a.toggle_solved(&slug)));
    store.on_sync_leetcode(|| with_app(|a| a.sync_leetcode(true)));
    store.on_leetcode_login(|| with_app(|a| a.leetcode_login()));
    store.on_leetcode_logout(|| with_app(|a| a.leetcode_logout()));
}

/// Builds the window and connects it to the stored state.
pub fn start(platform: Platform) -> AppWindow {
    let ui = AppWindow::new().expect("window");
    let app = Rc::new(RefCell::new(App::new(&ui, platform)));
    app.borrow().attach_models(&ui);
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    wire(&ui);
    {
        let mut app = app.borrow_mut();
        app.refresh();
        app.write_schedule();
        app.auto_check_github();
        app.auto_sync_leetcode();
        app.clock_timer.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(60), || with_app(|a| a.refresh()));
    }
    ui
}

/// Lets the platform layer tell the app it is in the foreground again.
pub fn notify_resumed() {
    let _ = slint::invoke_from_event_loop(|| with_app(|a| a.resumed()));
}

#[cfg(not(target_os = "android"))]
pub fn run_desktop() {
    let ui = start(Platform::new());
    if std::env::var_os("ROADMAP_SHOTS").is_some() {
        shots::run(&ui);
    }
    ui.run().expect("event loop");
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android_app: slint::android::AndroidApp) {
    use slint::android::android_activity::{MainEvent, PollEvent};
    slint::android::init_with_event_listener(android_app.clone(), |event| {
        if let PollEvent::Main(MainEvent::Resume { .. }) = event {
            notify_resumed();
        }
    })
    .expect("slint android backend");
    let ui = start(Platform::new(android_app));
    ui.run().expect("event loop");
    // The activity is gone. Android may keep the process and call this
    // function again in it, where the UI toolkit is already set up for the old
    // activity. Everything is saved on each change, so leave cleanly instead.
    std::process::exit(0);
}
