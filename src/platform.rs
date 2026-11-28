//! The few things that differ between Android and a desktop build: where
//! files live, the local clock, opening links, and the calls into the Java
//! side (reminders, home-screen widget, file pickers).

use chrono::{Duration, NaiveDate, NaiveDateTime, Utc};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};

static UTC_OFFSET_SECS: AtomicI32 = AtomicI32::new(0);

pub fn now_secs() -> i64 {
    Utc::now().timestamp()
}

/// Local wall-clock time.
pub fn now_local() -> NaiveDateTime {
    if let Some(fixed) = fixed_today() {
        return fixed.and_hms_opt(12, 0, 0).unwrap();
    }
    Utc::now().naive_utc() + Duration::seconds(UTC_OFFSET_SECS.load(Ordering::Relaxed) as i64)
}

/// How far the local clock is ahead of UTC, in seconds.
pub fn utc_offset_secs() -> i64 {
    UTC_OFFSET_SECS.load(Ordering::Relaxed) as i64
}

pub fn today() -> NaiveDate {
    now_local().date()
}

/// `ROADMAP_TODAY=2026-11-12` pins the date, for previews and screenshots.
fn fixed_today() -> Option<NaiveDate> {
    std::env::var("ROADMAP_TODAY").ok().and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok())
}

#[cfg(not(target_os = "android"))]
mod imp {
    use super::*;

    pub struct Platform {
        dir: PathBuf,
    }

    impl Platform {
        pub fn new() -> Platform {
            let dir = std::env::var_os("ROADMAP_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
                let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
                home.join(".local/share/roadmap-tracker")
            });
            let p = Platform { dir };
            p.refresh_clock();
            p
        }

        pub fn is_native(&self) -> bool {
            false
        }

        pub fn data_dir(&self) -> PathBuf {
            self.dir.clone()
        }

        pub fn refresh_clock(&self) {
            use chrono::Offset;
            let secs = chrono::Local::now().offset().fix().local_minus_utc();
            UTC_OFFSET_SECS.store(secs, Ordering::Relaxed);
        }

        pub fn open_url(&self, url: &str) {
            let _ = std::process::Command::new("xdg-open").arg(url).spawn();
        }

        /// Returns a message to show the user, if the export finished here.
        pub fn export_file(&self, path: &Path, _name: &str) -> Option<String> {
            Some(format!("Saved to {}", path.display()))
        }

        /// Desktop has no picker: a file dropped at `<data dir>/import.json` is used.
        pub fn pick_import(&self) -> Option<String> {
            let src = self.dir.join("import.json");
            if src.exists() {
                let _ = std::fs::rename(&src, self.dir.join("import_pending.json"));
                None
            } else {
                Some(format!("Put the file at {}", src.display()))
            }
        }

        pub fn sync_schedule(&self) {}

        pub fn request_notifications(&self) {}

        /// Desktop has no login screen: a file dropped at
        /// `<data dir>/leetcode_login_pending.txt` is used. Returns a message to show.
        pub fn start_leetcode_login(&self) -> Option<String> {
            Some(format!("Put LEETCODE_SESSION=... and csrftoken=... lines at {}", self.dir.join(crate::leetcode::PENDING_FILE).display()))
        }

        pub fn clear_leetcode_cookies(&self) {}
    }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use jni::objects::{JObject, JValue};
    use jni::JNIEnv;
    use slint::android::AndroidApp;

    pub struct Platform {
        app: AndroidApp,
    }

    impl Platform {
        pub fn new(app: AndroidApp) -> Platform {
            let p = Platform { app };
            p.refresh_clock();
            p
        }

        pub fn is_native(&self) -> bool {
            true
        }

        pub fn data_dir(&self) -> PathBuf {
            self.app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/local/tmp"))
        }

        /// Runs `f` with a JNI environment and the activity object. Local
        /// references made inside are released when it returns, since the
        /// Rust thread never goes back to Java to have them cleaned up.
        fn with_activity<R>(&self, f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>) -> Option<R> {
            let vm = unsafe { jni::JavaVM::from_raw(self.app.vm_as_ptr() as *mut jni::sys::JavaVM) }.ok()?;
            let mut env = vm.attach_current_thread().ok()?;
            let activity = unsafe { JObject::from_raw(self.app.activity_as_ptr() as jni::sys::jobject) };
            let mut output = None;
            let framed = env.with_local_frame(16, |env| -> jni::errors::Result<()> {
                output = Some(f(env, &activity)?);
                Ok(())
            });
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_describe();
                let _ = env.exception_clear();
            }
            framed.ok().and(output)
        }

        fn call_void(&self, method: &str) {
            self.with_activity(|env, activity| env.call_method(activity, method, "()V", &[]).map(|_| ()));
        }

        fn call_with_strings(&self, method: &str, args: &[&str]) {
            self.with_activity(|env, activity| {
                let mut owned = Vec::new();
                for a in args {
                    owned.push(JObject::from(env.new_string(a)?));
                }
                let values: Vec<JValue> = owned.iter().map(JValue::Object).collect();
                let sig = format!("({})V", "Ljava/lang/String;".repeat(args.len()));
                env.call_method(activity, method, &sig, &values).map(|_| ())
            });
        }

        pub fn refresh_clock(&self) {
            let secs = self.with_activity(|env, activity| env.call_method(activity, "utcOffsetSeconds", "()I", &[])?.i());
            if let Some(secs) = secs {
                UTC_OFFSET_SECS.store(secs, Ordering::Relaxed);
            }
        }

        pub fn open_url(&self, url: &str) {
            self.call_with_strings("openUrl", &[url]);
        }

        pub fn export_file(&self, path: &Path, name: &str) -> Option<String> {
            self.call_with_strings("exportBackup", &[&path.to_string_lossy(), name]);
            None
        }

        pub fn pick_import(&self) -> Option<String> {
            self.call_void("pickImport");
            None
        }

        /// Tells the Java side that `schedule.json` changed, so it can
        /// reschedule the reminder and redraw the home-screen widget.
        pub fn sync_schedule(&self) {
            self.call_void("syncSchedule");
        }

        pub fn request_notifications(&self) {
            self.call_void("requestNotificationPermission");
        }

        /// Opens the LeetCode login screen. It leaves the cookies in
        /// `files/leetcode_login_pending.txt` for Rust to pick up.
        pub fn start_leetcode_login(&self) -> Option<String> {
            self.call_void("openLeetCodeLogin");
            None
        }

        /// Forgets the cookies held by the web view of the login screen.
        pub fn clear_leetcode_cookies(&self) {
            self.call_void("clearLeetCodeCookies");
        }
    }
}

pub use imp::Platform;
