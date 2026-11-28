//! Reads the accepted submissions of the signed-in LeetCode account so the
//! DSA log can tick problems by itself.
//!
//! LeetCode has no official API for this. The calls below are the ones its
//! own website makes, so they can change without notice:
//!
//! * `POST /graphql` `userStatus { isSignedIn username }`: is the login valid?
//! * `GET /api/submissions/?offset=N&limit=20&lastkey=K`: the account's own
//!   submissions, newest first (needs the login cookie).
//! * `POST /graphql` `matchedUser(username)`: solved counts for the account.
//! * `POST /graphql` `recentAcSubmissionList(username, limit)`: the public
//!   list of the last accepted submissions, the fallback when the login has
//!   expired.
//!
//! The login cookie is only ever sent to `leetcode.com`, is kept in one file
//! that Android's backup is told to skip, and is not part of an exported
//! backup. This module never prints it.

use chrono::{DateTime, NaiveDate};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::dsa::Totals;

const SITE: &str = "https://leetcode.com";
const USER_AGENT: &str =
    "Mozilla/5.0 (Linux; Android 14; SM-M346B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Mobile Safari/537.36";
const PAGE_SIZE: u32 = 20;
/// At most this many pages (1000 submissions) are read in one sync.
const MAX_PAGES: u32 = 50;

pub const SESSION_FILE: &str = "leetcode_session";
/// Written by the Java login screen, picked up and deleted by Rust.
pub const PENDING_FILE: &str = "leetcode_login_pending.txt";

pub const MSG_LOGIN_AGAIN: &str = "Log in again for a full sync";
const MSG_NOT_LOGGED_IN: &str = "Log in to LeetCode to sync";
const MSG_NETWORK: &str = "Could not reach LeetCode. Check the connection.";
const MSG_UNEXPECTED: &str = "LeetCode sent an unexpected reply. It may have changed.";
const MSG_RATE: &str = "LeetCode is limiting requests. Try again in a few minutes.";

// ---- the login ----

/// The two cookies that make up a LeetCode login. Debug output hides them.
#[derive(Clone, PartialEq)]
pub struct Session {
    session: String,
    csrf: String,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(hidden)")
    }
}

/// Cookie values are plain tokens. Anything that could break out of a header is refused.
fn valid_token(value: &str) -> bool {
    !value.is_empty() && value.len() <= 4096 && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'+' | b'/' | b'='))
}

impl Session {
    pub fn new(session: &str, csrf: &str) -> Option<Session> {
        let (session, csrf) = (session.trim(), csrf.trim());
        if !valid_token(session) || !(csrf.is_empty() || valid_token(csrf)) {
            return None;
        }
        Some(Session { session: session.into(), csrf: csrf.into() })
    }

    /// Reads the `LEETCODE_SESSION=…` / `csrftoken=…` lines the login screen writes.
    pub fn parse(text: &str) -> Option<Session> {
        let (mut session, mut csrf) = ("", "");
        for line in text.lines() {
            match line.trim().split_once('=') {
                Some(("LEETCODE_SESSION", v)) => session = v,
                Some(("csrftoken", v)) => csrf = v,
                _ => {}
            }
        }
        Session::new(session, csrf)
    }

    pub fn to_file_text(&self) -> String {
        format!("LEETCODE_SESSION={}\ncsrftoken={}\n", self.session, self.csrf)
    }

    fn cookie_header(&self) -> String {
        if self.csrf.is_empty() {
            format!("LEETCODE_SESSION={}", self.session)
        } else {
            format!("LEETCODE_SESSION={}; csrftoken={}", self.session, self.csrf)
        }
    }
}

pub fn session_path(dir: &Path) -> PathBuf {
    dir.join(SESSION_FILE)
}

pub fn load_session(dir: &Path) -> Option<Session> {
    std::fs::read_to_string(session_path(dir)).ok().and_then(|t| Session::parse(&t))
}

/// Saves the login where only this app can read it.
pub fn save_session(dir: &Path, session: &Session) -> std::io::Result<()> {
    use std::io::Write;
    let path = session_path(dir);
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(session.to_file_text().as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, &path)
}

pub fn delete_session(dir: &Path) {
    let _ = std::fs::remove_file(session_path(dir));
    let _ = std::fs::remove_file(session_path(dir).with_extension("tmp"));
}

// ---- time ----

/// Local calendar day of a unix timestamp, for a clock `offset_secs` ahead of UTC.
pub fn local_date(ts: i64, offset_secs: i64) -> Option<NaiveDate> {
    DateTime::from_timestamp(ts.checked_add(offset_secs)?, 0).map(|t| t.date_naive())
}

/// Unix time of local midnight at the start of `date`.
pub fn local_midnight(date: NaiveDate, offset_secs: i64) -> i64 {
    date.and_hms_opt(0, 0, 0).map(|t| t.and_utc().timestamp()).unwrap_or(0) - offset_secs
}

// ---- parsing replies ----

/// A submission, reduced to what the log needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Submission {
    pub slug: String,
    pub title: String,
    pub timestamp: i64,
    pub accepted: bool,
}

fn as_i64(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

fn unexpected<T>() -> Result<T, String> {
    Err(MSG_UNEXPECTED.to_string())
}

/// `Some(username)` when signed in, `None` when LeetCode says there is no login.
pub fn parse_user_status(json: &str) -> Result<Option<String>, String> {
    let v: Value = serde_json::from_str(json).or_else(|_| unexpected())?;
    let Some(status) = v.pointer("/data/userStatus") else { return unexpected() };
    let signed_in = status.get("isSignedIn").and_then(Value::as_bool).unwrap_or(false);
    let name = status.get("username").and_then(Value::as_str).unwrap_or("");
    Ok(if signed_in && !name.is_empty() { Some(name.to_string()) } else { None })
}

/// One page of `/api/submissions/`.
#[derive(Debug, PartialEq)]
pub struct Page {
    pub items: Vec<Submission>,
    pub has_next: bool,
    pub last_key: String,
}

/// A reply without the `submissions_dump` list (for example "Authentication
/// credentials were not provided") is reported as a signed-out session.
pub fn parse_submissions_page(json: &str) -> Result<Page, PageError> {
    let v: Value = serde_json::from_str(json).map_err(|_| PageError::Unexpected)?;
    let Some(list) = v.get("submissions_dump").and_then(Value::as_array) else {
        return Err(if v.get("detail").is_some() { PageError::SignedOut } else { PageError::Unexpected });
    };
    let items = list
        .iter()
        .filter_map(|s| {
            Some(Submission {
                slug: s.get("title_slug")?.as_str()?.to_string(),
                title: s.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                timestamp: as_i64(s.get("timestamp")?)?,
                accepted: s.get("status_display").and_then(Value::as_str) == Some("Accepted"),
            })
        })
        .collect();
    Ok(Page {
        items,
        has_next: v.get("has_next").and_then(Value::as_bool).unwrap_or(false),
        last_key: v.get("last_key").and_then(Value::as_str).unwrap_or("").to_string(),
    })
}

#[derive(Debug, PartialEq)]
pub enum PageError {
    SignedOut,
    Unexpected,
}

/// Solved counts by difficulty from `matchedUser`.
pub fn parse_totals(json: &str) -> Result<Totals, String> {
    let v: Value = serde_json::from_str(json).or_else(|_| unexpected())?;
    let Some(user) = v.pointer("/data/matchedUser") else { return unexpected() };
    if user.is_null() {
        return Err("LeetCode has no account with that name".to_string());
    }
    let Some(list) = user.pointer("/submitStatsGlobal/acSubmissionNum").and_then(Value::as_array) else { return unexpected() };
    let mut totals = Totals::default();
    for entry in list {
        let count = entry.get("count").and_then(as_i64).unwrap_or(0).clamp(0, u32::MAX as i64) as u32;
        match entry.get("difficulty").and_then(Value::as_str) {
            Some("Easy") => totals.easy = count,
            Some("Medium") => totals.medium = count,
            Some("Hard") => totals.hard = count,
            _ => {}
        }
    }
    Ok(totals)
}

/// The public list of recent accepted submissions.
pub fn parse_recent_ac(json: &str) -> Result<Vec<Submission>, String> {
    let v: Value = serde_json::from_str(json).or_else(|_| unexpected())?;
    let Some(list) = v.pointer("/data/recentAcSubmissionList").and_then(Value::as_array) else { return unexpected() };
    Ok(list
        .iter()
        .filter_map(|s| {
            Some(Submission {
                slug: s.get("titleSlug")?.as_str()?.to_string(),
                title: s.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                timestamp: as_i64(s.get("timestamp")?)?,
                accepted: true,
            })
        })
        .collect())
}

// ---- the sync itself ----

#[derive(Debug, PartialEq)]
pub enum HttpError {
    /// 401 or 403: no valid login.
    Unauthorized,
    RateLimited,
    Status(u16),
    Network,
}

impl HttpError {
    fn message(&self) -> String {
        match self {
            HttpError::Unauthorized => MSG_LOGIN_AGAIN.to_string(),
            HttpError::RateLimited => MSG_RATE.to_string(),
            HttpError::Status(code) => format!("LeetCode answered with error {code}"),
            HttpError::Network => MSG_NETWORK.to_string(),
        }
    }
}

/// The two requests the sync needs. The real one talks to leetcode.com;
/// tests use recorded replies.
pub trait Http {
    /// Whether requests carry a login.
    fn has_session(&self) -> bool;
    /// `POST /graphql` with this body, returning the reply text.
    fn graphql(&self, body: &str) -> Result<String, HttpError>;
    /// `GET /api/submissions/`, returning the reply text.
    fn submissions(&self, offset: u32, last_key: &str) -> Result<String, HttpError>;
}

fn graphql_body(query: &str, variables: Value) -> String {
    json!({ "query": query, "variables": variables }).to_string()
}

fn user_status_body() -> String {
    graphql_body("query globalData { userStatus { isSignedIn username } }", json!({}))
}

fn totals_body(username: &str) -> String {
    graphql_body(
        "query userProfile($username: String!) { matchedUser(username: $username) { submitStatsGlobal { acSubmissionNum { difficulty count } } } }",
        json!({ "username": username }),
    )
}

fn recent_ac_body(username: &str) -> String {
    graphql_body(
        "query recentAc($username: String!, $limit: Int!) { recentAcSubmissionList(username: $username, limit: $limit) { id title titleSlug timestamp } }",
        json!({ "username": username, "limit": PAGE_SIZE }),
    )
}

/// First accepted solve of a problem on or after the fresh start.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub date: NaiveDate,
    pub title: String,
}

#[derive(Debug, PartialEq)]
pub struct Outcome {
    /// The account name (kept from before if the login is no longer valid).
    pub username: String,
    pub found: BTreeMap<String, Found>,
    /// Solved counts of the whole account, if LeetCode gave them.
    pub lifetime: Option<Totals>,
    /// Only the public list of the last 20 solves was read.
    pub partial: bool,
    /// Something to tell the user even though the sync worked.
    pub note: String,
}

/// Keeps, per problem, the earliest accepted submission at or after `baseline_ts`.
fn collect(found: &mut BTreeMap<String, Found>, items: &[Submission], baseline_ts: i64, offset_secs: i64) {
    for s in items.iter().filter(|s| s.accepted && s.timestamp >= baseline_ts) {
        let Some(date) = local_date(s.timestamp, offset_secs) else { continue };
        let entry = found.entry(s.slug.clone()).or_insert(Found { date, title: s.title.clone() });
        if date < entry.date {
            entry.date = date;
        }
    }
}

/// Reads what the account has solved since `baseline_ts` (unix seconds).
/// Blocks, so call it off the UI thread.
pub fn sync(http: &dyn Http, known_username: &str, baseline_ts: i64, offset_secs: i64) -> Result<Outcome, String> {
    let mut username = known_username.to_string();
    let mut signed_in = false;
    if http.has_session() {
        match http.graphql(&user_status_body()) {
            Ok(body) => {
                if let Some(name) = parse_user_status(&body)? {
                    username = name;
                    signed_in = true;
                }
            }
            Err(HttpError::Unauthorized) => {}
            Err(e) => return Err(e.message()),
        }
    }

    let mut found = BTreeMap::new();
    let mut note = String::new();
    let mut partial = !signed_in;
    if signed_in {
        match read_pages(http, baseline_ts, offset_secs, &mut found) {
            Ok(capped) => {
                if capped {
                    note = format!("Read the last {} submissions. Sync again to go further back.", MAX_PAGES * PAGE_SIZE);
                }
            }
            // The login expired in the middle of the sync.
            Err(PageFailure::SignedOut) => {
                partial = true;
                found.clear();
            }
            Err(PageFailure::Message(m)) => return Err(m),
        }
    }
    if partial {
        if username.is_empty() {
            return Err(MSG_NOT_LOGGED_IN.to_string());
        }
        let body = http.graphql(&recent_ac_body(&username)).map_err(|e| e.message())?;
        collect(&mut found, &parse_recent_ac(&body)?, baseline_ts, offset_secs);
        note = MSG_LOGIN_AGAIN.to_string();
    }

    // Totals are nice to have; a failure here does not fail the sync.
    let lifetime = http.graphql(&totals_body(&username)).ok().and_then(|b| parse_totals(&b).ok());
    Ok(Outcome { username, found, lifetime, partial, note })
}

enum PageFailure {
    SignedOut,
    Message(String),
}

/// Pages through the submissions, newest first, while they are newer than the
/// baseline. Returns whether it stopped at the page limit.
fn read_pages(http: &dyn Http, baseline_ts: i64, offset_secs: i64, found: &mut BTreeMap<String, Found>) -> Result<bool, PageFailure> {
    let (mut offset, mut last_key) = (0, String::new());
    for _ in 0..MAX_PAGES {
        let body = match http.submissions(offset, &last_key) {
            Ok(b) => b,
            Err(HttpError::Unauthorized) => return Err(PageFailure::SignedOut),
            Err(e) => return Err(PageFailure::Message(e.message())),
        };
        let page = match parse_submissions_page(&body) {
            Ok(p) => p,
            Err(PageError::SignedOut) => return Err(PageFailure::SignedOut),
            Err(PageError::Unexpected) => return Err(PageFailure::Message(MSG_UNEXPECTED.to_string())),
        };
        collect(found, &page.items, baseline_ts, offset_secs);
        let oldest = page.items.iter().map(|s| s.timestamp).min();
        if !page.has_next || page.items.is_empty() || oldest.is_some_and(|t| t < baseline_ts) {
            return Ok(false);
        }
        offset += PAGE_SIZE;
        last_key = page.last_key;
    }
    Ok(true)
}

// ---- the real connection ----

/// Talks to leetcode.com. The cookie goes nowhere else: redirects are not followed.
pub struct Live {
    agent: ureq::Agent,
    session: Option<Session>,
    pages_read: std::cell::Cell<u32>,
}

impl Live {
    pub fn new(session: Option<Session>) -> Live {
        let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).redirects(0).build();
        Live { agent, session, pages_read: std::cell::Cell::new(0) }
    }

    fn decorate(&self, request: ureq::Request) -> ureq::Request {
        let mut request = request.set("User-Agent", USER_AGENT).set("Referer", SITE).set("Origin", SITE).set("Accept", "application/json");
        if let Some(s) = &self.session {
            request = request.set("Cookie", &s.cookie_header());
            if !s.csrf.is_empty() {
                request = request.set("x-csrftoken", &s.csrf);
            }
        }
        request
    }

    fn finish(result: Result<ureq::Response, ureq::Error>) -> Result<String, HttpError> {
        match result {
            Ok(r) if r.status() < 300 => r.into_string().map_err(|_| HttpError::Network),
            Ok(r) => Err(HttpError::Status(r.status())),
            Err(ureq::Error::Status(401 | 403, _)) => Err(HttpError::Unauthorized),
            Err(ureq::Error::Status(429, _)) => Err(HttpError::RateLimited),
            Err(ureq::Error::Status(code, _)) => Err(HttpError::Status(code)),
            Err(_) => Err(HttpError::Network),
        }
    }
}

impl Http for Live {
    fn has_session(&self) -> bool {
        self.session.is_some()
    }

    fn graphql(&self, body: &str) -> Result<String, HttpError> {
        let request = self.decorate(self.agent.post(&format!("{SITE}/graphql"))).set("Content-Type", "application/json");
        Live::finish(request.send_string(body))
    }

    fn submissions(&self, offset: u32, last_key: &str) -> Result<String, HttpError> {
        // Be gentle: a short pause between pages.
        if self.pages_read.get() > 0 {
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
        self.pages_read.set(self.pages_read.get() + 1);
        let request = self
            .decorate(self.agent.get(&format!("{SITE}/api/submissions/")))
            .query("offset", &offset.to_string())
            .query("limit", &PAGE_SIZE.to_string())
            .query("lastkey", last_key);
        Live::finish(request.call())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    // Recorded in the shape LeetCode's own site uses (code and runtime trimmed).
    const USER_OK: &str = r#"{"data":{"userStatus":{"isSignedIn":true,"username":"sample-user"}}}"#;
    const USER_OUT: &str = r#"{"data":{"userStatus":{"isSignedIn":false,"username":""}}}"#;
    const NO_AUTH: &str = r#"{"detail":"Authentication credentials were not provided."}"#;

    /// Timestamps (UTC): 2 Dec 10:00, 1 Dec 10:00 (wrong answer), 1 Dec 09:00, 27 Nov 23:00 (28 Nov at UTC+5:30), 20 Nov.
    const PAGE_1: &str = r#"{"submissions_dump":[
        {"id":9004,"lang":"python3","time":"1 hour","timestamp":1796205600,"status_display":"Accepted","runtime":"3 ms","url":"/submissions/detail/9004/","is_pending":"Not Pending","title":"Valid Anagram","memory":"17 MB","code":"class Solution: pass","compare_result":"111","title_slug":"valid-anagram"},
        {"id":9003,"lang":"python3","time":"1 day","timestamp":1796120400,"status_display":"Wrong Answer","runtime":"N/A","url":"/submissions/detail/9003/","is_pending":"Not Pending","title":"Two Sum","memory":"N/A","code":"x","compare_result":"0","title_slug":"two-sum"}
        ],"has_next":true,"last_key":"key-page-2"}"#;
    const PAGE_2: &str = r#"{"submissions_dump":[
        {"id":9002,"lang":"python3","time":"1 day","timestamp":1796115600,"status_display":"Accepted","runtime":"40 ms","url":"/submissions/detail/9002/","is_pending":"Not Pending","title":"Two Sum","memory":"17 MB","code":"x","compare_result":"1","title_slug":"two-sum"},
        {"id":9001,"lang":"python3","time":"5 days","timestamp":1795820400,"status_display":"Accepted","runtime":"40 ms","url":"/submissions/detail/9001/","is_pending":"Not Pending","title":"Contains Duplicate","memory":"17 MB","code":"x","compare_result":"1","title_slug":"contains-duplicate"}
        ],"has_next":true,"last_key":"key-page-3"}"#;
    const PAGE_3: &str = r#"{"submissions_dump":[
        {"id":8000,"lang":"python3","time":"2 weeks","timestamp":1795190400,"status_display":"Accepted","runtime":"1 ms","url":"/submissions/detail/8000/","is_pending":"Not Pending","title":"Old Problem","memory":"1 MB","code":"x","compare_result":"1","title_slug":"old-problem"}
        ],"has_next":false,"last_key":""}"#;
    const TOTALS: &str = r#"{"data":{"matchedUser":{"submitStatsGlobal":{"acSubmissionNum":[{"difficulty":"All","count":61,"submissions":90},{"difficulty":"Easy","count":30,"submissions":50},{"difficulty":"Medium","count":25,"submissions":35},{"difficulty":"Hard","count":6,"submissions":5}]}}}}"#;
    const RECENT: &str = r#"{"data":{"recentAcSubmissionList":[
        {"id":"9004","title":"Valid Anagram","titleSlug":"valid-anagram","timestamp":"1796205600"},
        {"id":"9002","title":"Two Sum","titleSlug":"two-sum","timestamp":"1796115600"},
        {"id":"7000","title":"Before The Start","titleSlug":"before-the-start","timestamp":"1790000000"}
        ]}}"#;

    /// Replies are handed out in order; requests are recorded.
    struct Fake {
        session: bool,
        graphql: RefCell<VecDeque<Result<String, HttpError>>>,
        pages: RefCell<VecDeque<Result<String, HttpError>>>,
        asked: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(session: bool, graphql: Vec<Result<&str, HttpError>>, pages: Vec<Result<&str, HttpError>>) -> Fake {
            let own = |v: Vec<Result<&str, HttpError>>| v.into_iter().map(|r| r.map(String::from)).collect::<VecDeque<_>>();
            Fake { session, graphql: RefCell::new(own(graphql)), pages: RefCell::new(own(pages)), asked: RefCell::new(Vec::new()) }
        }
    }

    impl Http for Fake {
        fn has_session(&self) -> bool {
            self.session
        }
        fn graphql(&self, body: &str) -> Result<String, HttpError> {
            let name = body.split("\"query\":\"query ").nth(1).unwrap_or("").split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
            self.asked.borrow_mut().push(format!("graphql {name}"));
            self.graphql.borrow_mut().pop_front().unwrap_or(Err(HttpError::Network))
        }
        fn submissions(&self, offset: u32, last_key: &str) -> Result<String, HttpError> {
            self.asked.borrow_mut().push(format!("submissions {offset} {last_key}"));
            self.pages.borrow_mut().pop_front().unwrap_or(Err(HttpError::Network))
        }
    }

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    /// The fresh start used below: 2026-11-28, with the clock at UTC+5:30.
    const OFFSET: i64 = 5 * 3600 + 1800;

    fn baseline() -> i64 {
        local_midnight(d(2026, 11, 28), OFFSET)
    }

    #[test]
    fn time_helpers_follow_the_local_clock() {
        assert_eq!(local_date(1796205600, 0), Some(d(2026, 12, 2)));
        // 23:00 UTC is already the next day at UTC+5:30.
        let ts = local_midnight(d(2026, 11, 27), 0) + 23 * 3600;
        assert_eq!(local_date(ts, 0), Some(d(2026, 11, 27)));
        assert_eq!(local_date(ts, OFFSET), Some(d(2026, 11, 28)));
        assert_eq!(local_date(local_midnight(d(2026, 11, 28), OFFSET), OFFSET), Some(d(2026, 11, 28)));
        assert_eq!(local_date(local_midnight(d(2026, 11, 28), OFFSET) - 1, OFFSET), Some(d(2026, 11, 27)));
    }

    #[test]
    fn parses_the_status_reply() {
        assert_eq!(parse_user_status(USER_OK), Ok(Some("sample-user".to_string())));
        assert_eq!(parse_user_status(USER_OUT), Ok(None));
        assert!(parse_user_status("not json").is_err());
        assert!(parse_user_status(r#"{"errors":[{"message":"x"}]}"#).is_err());
    }

    #[test]
    fn parses_a_submissions_page() {
        let page = parse_submissions_page(PAGE_1).unwrap();
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0], Submission { slug: "valid-anagram".into(), title: "Valid Anagram".into(), timestamp: 1796205600, accepted: true });
        assert!(!page.items[1].accepted);
        assert!(page.has_next);
        assert_eq!(page.last_key, "key-page-2");
        assert_eq!(parse_submissions_page(NO_AUTH), Err(PageError::SignedOut));
        assert_eq!(parse_submissions_page("<html>blocked</html>"), Err(PageError::Unexpected));
        assert_eq!(parse_submissions_page(r#"{"hello":1}"#), Err(PageError::Unexpected));
        // Timestamps sent as text are read too.
        let page = parse_submissions_page(r#"{"submissions_dump":[{"title_slug":"a","title":"A","timestamp":"5","status_display":"Accepted"}],"has_next":false}"#).unwrap();
        assert_eq!(page.items[0].timestamp, 5);
    }

    #[test]
    fn parses_totals_and_the_public_list() {
        assert_eq!(parse_totals(TOTALS), Ok(Totals { easy: 30, medium: 25, hard: 6 }));
        assert_eq!(parse_totals(TOTALS).unwrap().all(), 61);
        assert!(parse_totals(r#"{"data":{"matchedUser":null}}"#).unwrap_err().contains("no account"));
        let recent = parse_recent_ac(RECENT).unwrap();
        assert_eq!(recent.len(), 3);
        assert_eq!(recent[0].slug, "valid-anagram");
        assert_eq!(recent[0].timestamp, 1796205600);
        assert!(recent.iter().all(|s| s.accepted));
        assert!(parse_recent_ac(r#"{"data":null}"#).is_err());
    }

    #[test]
    fn full_sync_pages_back_to_the_fresh_start() {
        let http = Fake::new(true, vec![Ok(USER_OK), Ok(TOTALS)], vec![Ok(PAGE_1), Ok(PAGE_2), Ok(PAGE_3)]);
        let out = sync(&http, "", baseline(), OFFSET).unwrap();
        assert_eq!(out.username, "sample-user");
        assert!(!out.partial && out.note.is_empty());
        assert_eq!(out.lifetime, Some(Totals { easy: 30, medium: 25, hard: 6 }));
        // Wrong answers and anything before the fresh start are left out;
        // Two Sum was accepted on 2026-12-01 (the failed try the same day does not count).
        let got: Vec<(&str, NaiveDate)> = out.found.iter().map(|(k, v)| (k.as_str(), v.date)).collect();
        assert_eq!(got, [("contains-duplicate", d(2026, 11, 28)), ("two-sum", d(2026, 12, 1)), ("valid-anagram", d(2026, 12, 2))]);
        assert_eq!(out.found["valid-anagram"].title, "Valid Anagram");
        // It followed the paging keys and stopped once a page reached back before the baseline.
        let asked = http.asked.borrow().clone();
        assert_eq!(asked, ["graphql globalData", "submissions 0 ", "submissions 20 key-page-2", "submissions 40 key-page-3", "graphql userProfile"]);
    }

    #[test]
    fn paging_stops_when_a_page_reaches_before_the_baseline() {
        // Page 2 already has a submission older than the baseline, so page 3 is never fetched.
        let baseline_ts = 1796115601; // just after Two Sum's accepted run on page 2
        let http = Fake::new(true, vec![Ok(USER_OK), Err(HttpError::Network)], vec![Ok(PAGE_1), Ok(PAGE_2)]);
        let out = sync(&http, "", baseline_ts, 0).unwrap();
        assert_eq!(out.found.keys().collect::<Vec<_>>(), ["valid-anagram"]);
        assert_eq!(http.asked.borrow().iter().filter(|a| a.starts_with("submissions")).count(), 2);
        // Totals failing is not an error.
        assert_eq!(out.lifetime, None);
    }

    #[test]
    fn same_problem_accepted_twice_keeps_the_earliest_day() {
        let items = vec![
            Submission { slug: "two-sum".into(), title: "Two Sum".into(), timestamp: local_midnight(d(2026, 12, 3), 0) + 100, accepted: true },
            Submission { slug: "two-sum".into(), title: "Two Sum".into(), timestamp: local_midnight(d(2026, 12, 1), 0) + 100, accepted: true },
            Submission { slug: "two-sum".into(), title: "Two Sum".into(), timestamp: local_midnight(d(2026, 11, 29), 0) + 100, accepted: false },
        ];
        let mut found = BTreeMap::new();
        collect(&mut found, &items, local_midnight(d(2026, 11, 28), 0), 0);
        assert_eq!(found["two-sum"].date, d(2026, 12, 1));
    }

    #[test]
    fn expired_login_falls_back_to_the_public_list() {
        // userStatus says signed out.
        let http = Fake::new(true, vec![Ok(USER_OUT), Ok(RECENT), Ok(TOTALS)], vec![]);
        let out = sync(&http, "sample-user", baseline(), OFFSET).unwrap();
        assert!(out.partial);
        assert_eq!(out.note, MSG_LOGIN_AGAIN);
        assert_eq!(out.username, "sample-user");
        assert_eq!(out.found.keys().collect::<Vec<_>>(), ["two-sum", "valid-anagram"], "the one before the start is dropped");
        assert!(http.asked.borrow().iter().all(|a| !a.starts_with("submissions")));

        // A 403 from userStatus is the same thing.
        let http = Fake::new(true, vec![Err(HttpError::Unauthorized), Ok(RECENT), Ok(TOTALS)], vec![]);
        assert!(sync(&http, "sample-user", baseline(), OFFSET).unwrap().partial);

        // The login runs out between the status check and the submissions.
        let http = Fake::new(true, vec![Ok(USER_OK), Ok(RECENT), Ok(TOTALS)], vec![Ok(PAGE_1), Ok(NO_AUTH)]);
        let out = sync(&http, "", baseline(), OFFSET).unwrap();
        assert!(out.partial);
        assert_eq!(out.found.len(), 2, "only the public list counts after that");

        // No login at all, but a known name: public list too.
        let http = Fake::new(false, vec![Ok(RECENT), Ok(TOTALS)], vec![]);
        assert!(sync(&http, "sample-user", baseline(), OFFSET).unwrap().partial);
    }

    #[test]
    fn errors_are_short_messages() {
        let http = Fake::new(false, vec![], vec![]);
        assert_eq!(sync(&http, "", baseline(), OFFSET), Err(MSG_NOT_LOGGED_IN.to_string()));
        let http = Fake::new(true, vec![Err(HttpError::Network)], vec![]);
        assert_eq!(sync(&http, "", baseline(), OFFSET), Err(MSG_NETWORK.to_string()));
        let http = Fake::new(true, vec![Err(HttpError::RateLimited)], vec![]);
        assert_eq!(sync(&http, "", baseline(), OFFSET), Err(MSG_RATE.to_string()));
        let http = Fake::new(true, vec![Ok(USER_OK)], vec![Err(HttpError::Status(500))]);
        assert_eq!(sync(&http, "", baseline(), OFFSET), Err("LeetCode answered with error 500".to_string()));
        let http = Fake::new(true, vec![Ok(USER_OK)], vec![Ok("<html>Just a moment...</html>")]);
        assert_eq!(sync(&http, "", baseline(), OFFSET), Err(MSG_UNEXPECTED.to_string()));
        let http = Fake::new(true, vec![Ok("<html>blocked</html>")], vec![]);
        assert_eq!(sync(&http, "", baseline(), OFFSET), Err(MSG_UNEXPECTED.to_string()));
    }

    #[test]
    fn the_page_limit_is_reported() {
        // The same page forever, always newer than the baseline.
        let forever = r#"{"submissions_dump":[{"title_slug":"a","title":"A","timestamp":1796205600,"status_display":"Accepted"}],"has_next":true,"last_key":"k"}"#;
        let pages: Vec<Result<&str, HttpError>> = (0..MAX_PAGES).map(|_| Ok(forever)).collect();
        let http = Fake::new(true, vec![Ok(USER_OK), Ok(TOTALS)], pages);
        let out = sync(&http, "", baseline(), OFFSET).unwrap();
        assert!(out.note.contains("1000"));
        assert_eq!(http.asked.borrow().iter().filter(|a| a.starts_with("submissions")).count(), MAX_PAGES as usize);
    }

    #[test]
    fn session_parsing_is_strict() {
        let s = Session::parse("LEETCODE_SESSION=abc.DEF-123_x\ncsrftoken=tok123\n").unwrap();
        assert_eq!(s.cookie_header(), "LEETCODE_SESSION=abc.DEF-123_x; csrftoken=tok123");
        assert_eq!(Session::parse(&s.to_file_text()), Some(s.clone()));
        assert_eq!(format!("{s:?}"), "Session(hidden)");
        assert!(Session::parse("csrftoken=only").is_none());
        assert!(Session::parse("LEETCODE_SESSION=").is_none());
        // Nothing that could add a header or a second cookie.
        assert!(Session::parse("LEETCODE_SESSION=a;b=c\n").is_none());
        assert!(Session::parse("LEETCODE_SESSION=a b\n").is_none());
        assert!(Session::new("abc", "x\r\nHost: evil").is_none());
        assert!(Session::new(&"a".repeat(5000), "").is_none());
        // The CSRF token is optional.
        assert_eq!(Session::new("abc", "").unwrap().cookie_header(), "LEETCODE_SESSION=abc");
    }

    #[test]
    fn the_login_file_is_private_and_can_be_removed() {
        let dir = std::env::temp_dir().join(format!("roadmap-test-lcsession-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load_session(&dir).is_none());
        let s = Session::new("sess-value", "csrf-value").unwrap();
        save_session(&dir, &s).unwrap();
        assert_eq!(load_session(&dir), Some(s.clone()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(session_path(&dir)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // Saving again replaces it, and no temp copy is left.
        save_session(&dir, &Session::new("other", "").unwrap()).unwrap();
        assert_eq!(load_session(&dir).unwrap().cookie_header(), "LEETCODE_SESSION=other");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        delete_session(&dir);
        assert!(load_session(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn requests_name_only_leetcode() {
        assert!(SITE.starts_with("https://leetcode.com"));
        let body: Value = serde_json::from_str(&totals_body("a\"b")).unwrap();
        // The name goes in as a variable, never into the query text.
        assert_eq!(body["variables"]["username"], "a\"b");
        assert!(!body["query"].as_str().unwrap().contains("a\"b"));
    }
}
