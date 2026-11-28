//! Roadmap tracker. The UI is in `ui/*.slint`; this crate holds the data,
//! the schedule logic and the glue between the two.

pub mod github;
pub mod plan;
pub mod platform;
pub mod roadmap;
pub mod state;
mod vm;

#[cfg(not(target_os = "android"))]
pub mod shots;

slint::include_modules!();

use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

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
    rm: Roadmap,
    st: State,
    models: Models,
    detail_week: u32,
    hits: Vec<RepoPush>,
    github_state: i32,
    github_message: String,
    last_github_check: i64,
    pending_import: Option<Imported>,
    /// Id of the roadmap waiting for the switch confirmation.
    pending_switch: Option<String>,
    awaiting_import_until: i64,
    last_schedule: String,
    last_day: chrono::NaiveDate,
    ticker: slint::Timer,
    toast_timer: slint::Timer,
    celebrate_timer: slint::Timer,
}

impl App {
    fn new(ui: &AppWindow, platform: Platform) -> App {
        let storage = Storage::new(platform.data_dir());
        storage.migrate_library();
        let rm = storage.load_roadmap();
        let st = storage.load_state(&rm);
        App {
            ui: ui.as_weak(),
            platform,
            storage,
            rm,
            st,
            models: Models::default(),
            detail_week: 0,
            hits: Vec::new(),
            github_state: 0,
            github_message: String::new(),
            last_github_check: 0,
            pending_import: None,
            pending_switch: None,
            awaiting_import_until: 0,
            last_schedule: String::new(),
            last_day: platform::today(),
            ticker: slint::Timer::default(),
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
    }

    /// Pushes everything derived from roadmap + state into the UI.
    fn refresh(&mut self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        let today = platform::today();
        self.last_day = today;
        let plan = Plan::new(&self.rm, &self.st, today);
        let m = &self.models;

        store.set_onboarded(self.st.start.is_some());
        store.set_roadmap_title(self.rm.title.as_str().into());
        store.set_roadmap_subtitle(self.rm.subtitle.to_uppercase().into());
        store.set_overview(self.rm.overview.as_str().into());
        store.set_rule(self.rm.rule.as_str().into());
        store.set_outcomes(strings(&self.rm.outcomes));
        store.set_start_options(ModelRc::new(VecModel::from(vm::start_options(today))));
        // From Thursday on, most of the week's learning days are gone.
        store.set_start_default(if chrono::Datelike::weekday(&today).num_days_from_monday() >= 3 { 1 } else { 0 });
        store.set_stage_labels(strings(&self.rm.project_stages));
        store.set_channels(strings(&self.rm.outreach.channels));
        store.set_statuses(strings(self.rm.outreach.status_names()));
        store.set_tracker_label(self.rm.outreach.tab.as_str().into());

        store.set_today(vm::today(&plan, &self.hits));
        sync(&m.today_topics, vm::today_topics(&plan));
        sync(&m.days, vm::days(&plan));
        sync(&m.weeks, vm::weeks(&plan));
        store.set_roadmap_summary(vm::roadmap_summary(&plan).into());

        if self.detail_week != 0 {
            store.set_detail(vm::detail(&plan, self.detail_week));
            sync(&m.detail_topics, vm::detail_topics(&plan, self.detail_week));
            sync(&m.detail_links, vm::detail_links(&plan, self.detail_week));
            sync(&m.repo_hits, vm::repo_hits(&plan, &self.hits, self.detail_week));
        }
        store.set_github_state(self.github_state);
        store.set_github_message(self.github_message.as_str().into());

        sync(&m.projects, vm::projects(&plan));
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
        sync(&m.roadmaps, vm::roadmap_rows(&library, &self.rm, &self.st, |id| self.storage.archived_state(id), today));
        store.set_timer_running(self.st.timer_started.is_some());
        self.update_timer_text();
        self.update_ticker();
    }

    /// Saves state and refreshes the UI and the reminder/widget schedule.
    fn commit(&mut self) {
        if let Err(e) = self.storage.save_state(&self.st) {
            self.toast(&format!("Could not save: {e}"));
        }
        self.refresh();
        self.write_schedule();
    }

    fn write_schedule(&mut self) {
        let schedule = vm::schedule_json(&self.rm, &self.st, platform::today());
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

    // ---- timer ----

    fn timer_elapsed(&self) -> i64 {
        self.st.timer_started.map(|t| (platform::now_secs() - t).max(0)).unwrap_or(0)
    }

    fn update_timer_text(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let secs = self.timer_elapsed();
        let text = if secs >= 3600 {
            format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
        } else {
            format!("{:02}:{:02}", secs / 60, secs % 60)
        };
        ui.global::<Store>().set_timer_text(text.into());
    }

    /// The one-second tick only runs while something needs it.
    fn update_ticker(&mut self) {
        let needed = self.st.timer_started.is_some() || self.awaiting_import_until > platform::now_secs();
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
        if platform::today() != self.last_day {
            self.refresh();
            self.write_schedule();
        }
        self.update_ticker();
    }

    fn toggle_timer(&mut self) {
        match self.st.timer_started.take() {
            Some(started) => {
                // A forgotten timer is capped rather than logging a whole day.
                let secs = (platform::now_secs() - started).clamp(0, 6 * 3600);
                let minutes = ((secs + 30) / 60) as u32;
                if minutes > 0 {
                    self.st.add_minutes(platform::today(), minutes);
                    self.toast(&format!("Logged {}", vm::fmt_minutes(minutes)));
                } else {
                    self.toast("Under a minute, nothing logged");
                }
            }
            None => self.st.timer_started = Some(platform::now_secs()),
        }
        self.commit();
    }

    // ---- week content ----

    fn open_week(&mut self, n: u32) {
        if self.rm.week(n).is_none() {
            return;
        }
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
    fn change_week(&mut self, n: u32, change: impl FnOnce(&mut State)) {
        let was_complete = self.plan().week_complete(n);
        change(&mut self.st);
        let now_complete = self.plan().week_complete(n);
        if now_complete && !was_complete {
            self.celebrate(&format!("Week {n} complete"), "Every topic ticked, built and pushed.");
        }
        self.commit();
    }

    fn toggle_topic(&mut self, key: &str) {
        let Some(n) = key.strip_prefix('w').and_then(|k| k.split('.').next()).and_then(|k| k.parse::<u32>().ok()) else { return };
        let today = platform::today();
        let key = key.to_string();
        self.change_week(n, |st| {
            if st.topics.remove(&key).is_none() {
                st.topics.insert(key, today);
            }
        });
    }

    fn toggle_build(&mut self, n: u32) {
        let today = platform::today();
        self.change_week(n, |st| {
            if st.builds.remove(&n).is_none() {
                st.builds.insert(n, today);
            }
        });
    }

    fn set_ship(&mut self, n: u32, url: &str) {
        let mut url = url.trim().to_string();
        if url.is_empty() {
            self.st.ships.remove(&n);
            self.commit();
            return;
        }
        if !url.starts_with("http://") && !url.starts_with("https://") {
            url = format!("https://{url}");
        }
        let was_shipped = self.plan().is_shipped(n);
        let was_complete = self.plan().week_complete(n);
        self.st.ships.insert(n, Ship { url, date: Some(platform::today()) });
        if !was_shipped {
            let plan = self.plan();
            let streak = plan.streak();
            let title = if plan.week_complete(n) && !was_complete { format!("Week {n} complete") } else { format!("Week {n} pushed") };
            let text = if streak > 1 { format!("{streak} weeks in a row.") } else { "The week ends with something on GitHub.".to_string() };
            self.celebrate(&title, &text);
        }
        self.github_message.clear();
        self.commit();
    }

    fn set_note(&mut self, n: u32, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            self.st.notes.remove(&n);
        } else {
            self.st.notes.insert(n, text.to_string());
        }
        self.commit();
    }

    fn defer_week(&mut self, n: u32) {
        if plan::defer_week(&self.rm, &mut self.st, n) {
            self.toast(&format!("Week {n} moved to the end"));
        }
        self.commit();
    }

    fn undefer_week(&mut self, n: u32) {
        plan::undefer_week(&mut self.st, n);
        self.toast(&format!("Week {n} is back in order"));
        self.commit();
    }

    // ---- projects ----

    fn toggle_stage(&mut self, id: &str, stage: usize) {
        let before = vm::projects_finished(&self.rm, &self.st);
        self.st.toggle_stage(id, stage, self.rm.project_stages.len());
        let after = vm::projects_finished(&self.rm, &self.st);
        if after > before {
            let title = self.rm.projects.iter().find(|p| p.id == id).map(|p| p.title.clone()).unwrap_or_default();
            self.celebrate("Project finished", &format!("{title}: {after} of {} done.", self.rm.projects.len()));
        }
        self.commit();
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

    fn set_exam_mode(&mut self, on: bool) {
        plan::set_exam_mode(&self.rm, &mut self.st, platform::today(), on);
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

    // ---- backup, import, other roadmaps ----

    fn export_backup(&mut self) {
        let name = format!("roadmap-backup-{}.json", platform::today().format("%Y-%m-%d"));
        match self.storage.write_file(&name, &state::make_backup(&self.rm, &self.st)) {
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
                self.pending_import = Some(Imported::Backup(backup));
                nav.invoke_confirm(
                    1,
                    "Restore this backup?".into(),
                    format!("It replaces the current progress with the backup of \"{title}\".").into(),
                    "Restore".into(),
                );
            }
            Ok(Imported::Roadmap(json)) => {
                let title = Roadmap::parse(&json).map(|r| r.title).unwrap_or_default();
                self.pending_import = Some(Imported::Roadmap(json));
                nav.invoke_confirm(
                    2,
                    format!("Load \"{title}\"?").into(),
                    "The current roadmap pauses and carries on where it stopped if you come back to it.".into(),
                    "Load".into(),
                );
            }
            Err(message) => self.toast(&message),
        }
    }

    /// Loads a roadmap definition (and, for a backup, its progress), setting the current one aside.
    fn switch_roadmap(&mut self, json: &str, restored: Option<State>) {
        let result = self.storage.switch_roadmap(&self.st, json, platform::today());
        self.finish_switch(result, restored);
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
        let result = self.storage.switch_to(&self.st, id, platform::today());
        self.finish_switch(result, None);
    }

    /// A roadmap was tapped in the list: ask before setting the current one aside.
    fn ask_switch(&mut self, id: &str) {
        if id == self.rm.id {
            return;
        }
        let Some(target) = self.storage.library().into_iter().find(|r| r.id == id) else { return };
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
                self.switch_roadmap(&json, Some(backup.state));
            }
            (2, Some(Imported::Roadmap(json))) => self.switch_roadmap(&json, None),
            (3, _) => {
                if let Some(id) = self.pending_switch.take() {
                    let result = self.storage.switch_to(&self.st, &id, platform::today());
                    self.finish_switch(result, None);
                }
            }
            _ => {}
        }
    }

    /// Called when the app comes back to the foreground.
    fn resumed(&mut self) {
        self.platform.refresh_clock();
        self.refresh();
        self.write_schedule();
        self.check_import();
        self.auto_check_github();
    }
}

fn wire(ui: &AppWindow) {
    let store = ui.global::<Store>();
    store.on_choose_start(|i| with_app(|a| a.choose_start(i as i64)));
    store.on_shift_start(|w| with_app(|a| a.shift_start(w as i64)));
    store.on_open_week(|n| with_app(|a| a.open_week(n.max(0) as u32)));
    store.on_toggle_topic(|key| with_app(|a| a.toggle_topic(&key)));
    store.on_toggle_build(|n| with_app(|a| a.toggle_build(n.max(0) as u32)));
    store.on_set_ship(|n, url| with_app(|a| a.set_ship(n.max(0) as u32, &url)));
    store.on_set_note(|n, text| with_app(|a| a.set_note(n.max(0) as u32, &text)));
    store.on_defer_week(|n| with_app(|a| a.defer_week(n.max(0) as u32)));
    store.on_undefer_week(|n| with_app(|a| a.undefer_week(n.max(0) as u32)));
    store.on_toggle_stage(|id, stage| with_app(|a| a.toggle_stage(&id, stage.max(0) as usize)));
    store.on_add_outreach(|name, channel, note, deadline| with_app(|a| a.add_outreach(&name, &channel, &note, &deadline)));
    store.on_set_outreach_deadline(|id, text| with_app(|a| a.set_outreach_deadline(id.max(0) as u32, &text)));
    store.on_set_outreach_status(|id, status| with_app(|a| a.set_outreach_status(id.max(0) as u32, status.clamp(0, 4) as u8)));
    store.on_delete_outreach(|id| with_app(|a| a.delete_outreach(id.max(0) as u32)));
    store.on_log_minutes(|m| with_app(|a| a.log_minutes(m.clamp(0, 24 * 60) as u32)));
    store.on_undo_log(|| with_app(|a| a.undo_log()));
    store.on_toggle_timer(|| with_app(|a| a.toggle_timer()));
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
