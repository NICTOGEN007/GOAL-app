//! Desktop-only: drives the UI through a scripted tour and saves a PNG of
//! each step. Enabled with `ROADMAP_SHOTS=<dir>`; used to review the design
//! without a phone.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition};

use crate::{with_app, AppWindow, Nav};

enum Step {
    Wait(u64),
    Shot(String),
    Tab(i32),
    Page(i32),
    Sheet(i32),
    /// Open the edit sheet for the n-th entry in the list.
    Edit(i32),
    Tap(f32, f32),
    Scroll(f32),
    Do(fn(&mut crate::App)),
    /// Switch to the roadmap with this id, as if confirmed in Settings.
    Switch(String),
    /// Log an entry: `name|channel|note|deadline`.
    Add(String),
    /// Resize the window (logical pixels).
    Size(f32, f32),
    /// Open the detail page of week n.
    Week(u32),
    /// Open the detail page of week n of the minor roadmap.
    MinorWeek(u32),
    /// Show the minor (1) or the major (0) roadmap on the Roadmap tab.
    Side(bool),
    Quit,
}

fn script() -> Vec<Step> {
    use Step::*;
    let custom = std::env::var("ROADMAP_SHOTS_SCRIPT").unwrap_or_default();
    if custom == "onboarding" {
        return vec![Wait(400), Shot("00-onboarding-mid".into()), Wait(1800), Shot("00-onboarding".into()), Quit];
    }
    if custom.contains(':') {
        return parse(&custom);
    }
    let named: Vec<Step> = vec![
        Wait(350),
        Shot("01-today-entering".into()),
        Wait(1500),
        Shot("01-today".into()),
        Scroll(-520.0),
        Wait(500),
        Shot("02-today-lower".into()),
        Tab(1),
        Wait(1600),
        Shot("03-roadmap".into()),
        Scroll(-700.0),
        Wait(500),
        Shot("04-roadmap-lower".into()),
        Do(|a| a.open_week(false, 3)),
        Wait(220),
        Shot("05-week-sliding".into()),
        Wait(1500),
        Shot("05-week".into()),
        Scroll(-640.0),
        Wait(500),
        Shot("06-week-lower".into()),
        Scroll(-900.0),
        Wait(500),
        Shot("07-week-bottom".into()),
        Page(0),
        Wait(600),
        Tab(2),
        Wait(1600),
        Shot("08-dsa".into()),
        Scroll(-900.0),
        Wait(500),
        Shot("08-dsa-lower".into()),
        Tab(3),
        Wait(1600),
        Shot("09-outreach".into()),
        Sheet(2),
        Wait(700),
        Shot("10-outreach-sheet".into()),
        Sheet(0),
        Wait(500),
        Tab(4),
        Wait(1600),
        Shot("11-progress".into()),
        Scroll(-760.0),
        Wait(500),
        Shot("12-progress-lower".into()),
        Page(2),
        Wait(1500),
        Shot("13-settings".into()),
        Page(0),
        Wait(500),
        Tab(0),
        Wait(800),
        Sheet(1),
        Wait(700),
        Shot("14-log-time".into()),
        Sheet(0),
        Wait(400),
        Do(|a| a.celebrate("Week 3 pushed", "3 weeks in a row.")),
        Wait(700),
        Shot("15-celebration".into()),
        Wait(900),
        Shot("16-celebration-late".into()),
        Quit,
    ];
    named
}

/// A tiny script format for driving the UI with real pointer events:
/// `wait:500;tap:206,773;scroll:-300;shot:name;tab:1;quit`.
/// `switch:<roadmap id>` and `add:name|channel|note|deadline` change the data;
/// switching to a minor roadmap runs it next to the major one.
/// `side:1` shows the minor on the Roadmap tab and `minorweek:2` opens one of its weeks.
fn parse(text: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let (verb, arg) = part.split_once(':').unwrap_or((part, ""));
        let num = |s: &str| s.trim().parse::<f32>().unwrap_or(0.0);
        match verb {
            "wait" => steps.push(Step::Wait(num(arg) as u64)),
            "shot" => steps.push(Step::Shot(arg.to_string())),
            "tab" => steps.push(Step::Tab(num(arg) as i32)),
            "page" => steps.push(Step::Page(num(arg) as i32)),
            "sheet" => steps.push(Step::Sheet(num(arg) as i32)),
            "edit" => steps.push(Step::Edit(num(arg) as i32)),
            "scroll" => steps.push(Step::Scroll(num(arg))),
            "week" => steps.push(Step::Week(num(arg) as u32)),
            "minorweek" => steps.push(Step::MinorWeek(num(arg) as u32)),
            "side" => steps.push(Step::Side(num(arg) != 0.0)),
            "size" => {
                let (w, h) = arg.split_once(',').unwrap_or(("412", "915"));
                steps.push(Step::Size(num(w), num(h)));
            }
            "tap" => {
                let (x, y) = arg.split_once(',').unwrap_or(("0", "0"));
                steps.push(Step::Tap(num(x), num(y)));
            }
            "switch" => steps.push(Step::Switch(arg.to_string())),
            "add" => steps.push(Step::Add(arg.to_string())),
            "quit" => steps.push(Step::Quit),
            _ => eprintln!("unknown step: {part}"),
        }
    }
    steps.push(Step::Quit);
    steps
}

pub fn run(ui: &AppWindow) {
    let dir = PathBuf::from(std::env::var("ROADMAP_SHOTS").unwrap_or_else(|_| "shots".into()));
    let _ = std::fs::create_dir_all(&dir);
    let steps = Rc::new(script());
    let index = Rc::new(Cell::new(0usize));
    let weak = ui.as_weak();
    next(weak, steps, index, dir);
}

fn next(weak: slint::Weak<AppWindow>, steps: Rc<Vec<Step>>, index: Rc<Cell<usize>>, dir: PathBuf) {
    let Some(ui) = weak.upgrade() else { return };
    let i = index.get();
    let Some(step) = steps.get(i) else { return };
    index.set(i + 1);
    let mut delay = 30;
    match step {
        Step::Wait(ms) => delay = *ms,
        Step::Shot(name) => match ui.window().take_snapshot() {
            Ok(buffer) => {
                let path = dir.join(format!("{name}.png"));
                let _ = image::save_buffer(&path, buffer.as_bytes(), buffer.width(), buffer.height(), image::ColorType::Rgba8);
            }
            Err(e) => eprintln!("snapshot {name} failed: {e}"),
        },
        Step::Tab(t) => ui.global::<Nav>().set_tab(*t),
        Step::Page(p) => ui.global::<Nav>().set_page(*p),
        Step::Sheet(s) => ui.global::<Nav>().set_sheet(*s),
        Step::Edit(i) => {
            let nav = ui.global::<Nav>();
            nav.set_edit_outreach_index(*i);
            nav.set_sheet(3);
        }
        Step::Tap(x, y) => {
            let position = LogicalPosition::new(*x, *y);
            ui.window().dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
            ui.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        }
        Step::Scroll(dy) => {
            let size = ui.window().size().to_logical(ui.window().scale_factor());
            let position = LogicalPosition::new(size.width / 2.0, size.height / 2.0);
            ui.window().dispatch_event(WindowEvent::PointerMoved { position });
            ui.window().dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: *dy });
        }
        Step::Size(w, h) => ui.window().set_size(slint::LogicalSize::new(*w, *h)),
        Step::Week(n) => with_app(|a| a.open_week(false, *n)),
        Step::MinorWeek(n) => with_app(|a| a.open_week(true, *n)),
        Step::Side(minor) => with_app(|a| a.set_side(*minor)),
        Step::Do(f) => with_app(|a| f(a)),
        Step::Switch(id) => with_app(|a| a.shot_switch(id)),
        Step::Add(text) => with_app(|a| {
            let mut parts = text.split('|');
            let mut next = || parts.next().unwrap_or("").to_string();
            let (name, channel, note, due) = (next(), next(), next(), next());
            a.add_outreach(&name, &channel, &note, &due);
        }),
        Step::Quit => {
            let _ = slint::quit_event_loop();
            return;
        }
    }
    slint::Timer::single_shot(Duration::from_millis(delay), move || next(weak, steps, index, dir));
}
