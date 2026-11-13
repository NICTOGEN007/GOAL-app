//! Looks at a user's public repositories to see what was pushed recently.
//! Uses the unauthenticated GitHub REST API (60 requests an hour per IP).

use chrono::{DateTime, Utc};
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq)]
pub struct RepoPush {
    pub name: String,
    pub url: String,
    pub pushed_at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct ApiRepo {
    name: String,
    html_url: String,
    pushed_at: Option<DateTime<Utc>>,
    #[serde(default)]
    fork: bool,
}

/// GitHub usernames: letters, digits and single hyphens, at most 39 characters.
pub fn valid_user(user: &str) -> bool {
    !user.is_empty()
        && user.len() <= 39
        && user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !user.starts_with('-')
        && !user.ends_with('-')
        && !user.contains("--")
}

/// Accepts a bare name, `@name`, or a profile URL.
pub fn clean_user(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    let s = s.rsplit('/').next().unwrap_or(s);
    s.trim_start_matches('@').to_string()
}

pub fn parse_repos(json: &str) -> Result<Vec<RepoPush>, String> {
    let repos: Vec<ApiRepo> = serde_json::from_str(json).map_err(|_| "GitHub sent an unexpected reply".to_string())?;
    let mut out: Vec<RepoPush> = repos
        .into_iter()
        .filter(|r| !r.fork)
        .filter_map(|r| r.pushed_at.map(|p| RepoPush { name: r.name, url: r.html_url, pushed_at: p }))
        .collect();
    out.sort_by(|a, b| b.pushed_at.cmp(&a.pushed_at));
    Ok(out)
}

/// Most recently pushed public repositories of `user`. Blocks; call off the UI thread.
pub fn fetch_recent(user: &str) -> Result<Vec<RepoPush>, String> {
    if !valid_user(user) {
        return Err("That does not look like a GitHub username".into());
    }
    let url = format!("https://api.github.com/users/{user}/repos?sort=pushed&per_page=20");
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(15)).build();
    let response = agent
        .get(&url)
        .set("User-Agent", "roadmap-tracker")
        .set("Accept", "application/vnd.github+json")
        .call();
    match response {
        Ok(r) => parse_repos(&r.into_string().map_err(|_| "Could not read GitHub's reply".to_string())?),
        Err(ureq::Error::Status(404, _)) => Err(format!("GitHub has no user called {user}")),
        Err(ureq::Error::Status(403, _)) | Err(ureq::Error::Status(429, _)) => {
            Err("GitHub is rate-limiting this network. Try again in a while.".into())
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("GitHub answered with error {code}")),
        Err(_) => Err("Could not reach GitHub. Check the connection.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
      {"id":1,"name":"older","full_name":"me/older","html_url":"https://github.com/me/older","fork":false,"pushed_at":"2026-11-02T10:00:00Z"},
      {"id":2,"name":"invoice-bot","full_name":"me/invoice-bot","html_url":"https://github.com/me/invoice-bot","fork":false,"pushed_at":"2026-11-14T18:30:00Z"},
      {"id":3,"name":"a-fork","full_name":"me/a-fork","html_url":"https://github.com/me/a-fork","fork":true,"pushed_at":"2026-11-15T09:00:00Z"},
      {"id":4,"name":"empty","full_name":"me/empty","html_url":"https://github.com/me/empty","fork":false,"pushed_at":null}
    ]"#;

    #[test]
    fn parses_and_orders_repos() {
        let repos = parse_repos(SAMPLE).unwrap();
        assert_eq!(repos.len(), 2, "forks and never-pushed repos are left out");
        assert_eq!(repos[0].name, "invoice-bot");
        assert_eq!(repos[0].url, "https://github.com/me/invoice-bot");
        assert_eq!(repos[1].name, "older");
    }

    #[test]
    fn rejects_error_payloads() {
        assert!(parse_repos(r#"{"message":"Not Found"}"#).is_err());
        assert!(parse_repos("").is_err());
    }

    #[test]
    fn username_handling() {
        assert!(valid_user("octocat"));
        assert!(valid_user("a-b-1"));
        assert!(!valid_user(""));
        assert!(!valid_user("-abc"));
        assert!(!valid_user("abc-"));
        assert!(!valid_user("a--b"));
        assert!(!valid_user("has space"));
        assert!(!valid_user("a/b"));
        assert!(!valid_user(&"x".repeat(40)));
        assert_eq!(clean_user(" @octocat "), "octocat");
        assert_eq!(clean_user("https://github.com/octocat/"), "octocat");
        assert_eq!(clean_user("octocat"), "octocat");
    }
}
