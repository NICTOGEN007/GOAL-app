//! Headless preview: runs the app on Slint's software renderer, with no window, and plays the
//! `ROADMAP_SHOTS_SCRIPT` tour (see `shots.rs`) into PNG files. Size and scale follow the
//! phone: `ROADMAP_PREVIEW_SIZE=412,915` (logical) and `ROADMAP_PREVIEW_SCALE=2`.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, PlatformError, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize};

type Job = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Queue {
    jobs: Mutex<VecDeque<Job>>,
    quit: Mutex<bool>,
}

struct Proxy(Arc<Queue>);

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        *self.0.quit.lock().unwrap() = true;
        Ok(())
    }
    fn invoke_from_event_loop(&self, event: Job) -> Result<(), slint::EventLoopError> {
        self.0.jobs.lock().unwrap().push_back(event);
        Ok(())
    }
}

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
    started: Instant,
    queue: Arc<Queue>,
}

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.started.elapsed()
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Proxy(self.queue.clone())))
    }
    fn run_event_loop(&self) -> Result<(), PlatformError> {
        loop {
            slint::platform::update_timers_and_animations();
            let job = self.queue.jobs.lock().unwrap().pop_front();
            if let Some(job) = job {
                job();
            }
            if *self.queue.quit.lock().unwrap() {
                return Ok(());
            }
            // Keep animations moving in real time while the tour waits.
            std::thread::sleep(Duration::from_millis(8));
        }
    }
}

fn pair(var: &str, default: (f32, f32)) -> (f32, f32) {
    std::env::var(var)
        .ok()
        .and_then(|v| v.split_once(',').map(|(a, b)| (a.trim().parse().unwrap_or(default.0), b.trim().parse().unwrap_or(default.1))))
        .unwrap_or(default)
}

fn main() {
    let (w, h) = pair("ROADMAP_PREVIEW_SIZE", (412.0, 915.0));
    let scale: f32 = std::env::var("ROADMAP_PREVIEW_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(2.0);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
    window.set_size(PhysicalSize::new((w * scale) as u32, (h * scale) as u32));
    let queue = Arc::new(Queue::default());
    slint::platform::set_platform(Box::new(Headless { window: window.clone(), started: Instant::now(), queue })).expect("platform");

    let ui = roadmap::start(roadmap::platform::Platform::new());
    // A phone has a status bar; leave room for one, as the real device does.
    let top: f32 = std::env::var("ROADMAP_PREVIEW_TOP").ok().and_then(|v| v.parse().ok()).unwrap_or(40.0);
    ui.set_preview_top_inset(top);
    ui.show().expect("show");
    roadmap::shots::run(&ui);
    ui.run().expect("event loop");
}
