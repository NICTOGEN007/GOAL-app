//! Roadmap definition. The whole app is driven by this data, so another
//! roadmap can be loaded by supplying a JSON file with the same shape.

use serde::{Deserialize, Serialize};

pub const DEFAULT_ROADMAP: &str = include_str!("../assets/roadmap.json");

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Roadmap {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub overview: String,
    pub skills: String,
    pub rule: String,
    pub budget: Budget,
    pub routine: Vec<Routine>,
    pub outcomes: Vec<String>,
    pub project_stages: Vec<String>,
    pub projects: Vec<Project>,
    pub profiles: Vec<String>,
    pub outreach: OutreachCfg,
    pub fall_behind: FallBehind,
    pub months: Vec<Month>,
    pub courses: Vec<Course>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Budget {
    pub min_hours: f32,
    pub max_hours: f32,
}

impl Default for Budget {
    fn default() -> Self {
        Budget { min_hours: 10.0, max_hours: 12.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Routine {
    /// ISO weekdays, 1 = Monday … 7 = Sunday.
    pub days: Vec<u32>,
    /// One of `learn`, `rest`, `build`, `polish`.
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub hours: f32,
    pub label: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Project {
    pub id: String,
    pub week: u32,
    pub title: String,
    pub desc: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct OutreachCfg {
    pub target: u32,
    pub from_month: u32,
    pub channels: Vec<String>,
    pub pricing: String,
    pub tip: String,
}

impl Default for OutreachCfg {
    fn default() -> Self {
        OutreachCfg {
            target: 0,
            from_month: 1,
            channels: vec!["Email".into(), "LinkedIn".into()],
            pricing: String::new(),
            tip: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FallBehind {
    pub text: String,
    pub skippable_weeks: Vec<u32>,
    pub critical_weeks: Vec<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Month {
    pub title: String,
    pub goal: String,
    pub checkpoint: String,
    pub explain: Vec<String>,
    pub checks: Vec<String>,
    pub weeks: Vec<Week>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Week {
    pub n: u32,
    pub title: String,
    pub groups: Vec<Group>,
    pub build: String,
    pub project: Option<String>,
    /// Whether the week is expected to end with a GitHub push.
    pub ship: bool,
    pub links: Vec<Link>,
}

impl Default for Week {
    fn default() -> Self {
        Week {
            n: 0,
            title: String::new(),
            groups: Vec::new(),
            build: String::new(),
            project: None,
            ship: true,
            links: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Group {
    pub title: String,
    pub items: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Link {
    pub label: String,
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Course {
    pub label: String,
    pub url: String,
    pub covers: String,
    pub weeks: String,
}

/// A week together with where it sits in the roadmap.
#[derive(Clone, Copy)]
pub struct WeekRef<'a> {
    /// Zero-based month index.
    pub month: usize,
    pub week: &'a Week,
}

impl Roadmap {
    pub fn default_roadmap() -> Roadmap {
        Roadmap::parse(DEFAULT_ROADMAP).expect("bundled roadmap is valid")
    }

    pub fn parse(json: &str) -> Result<Roadmap, String> {
        let rm: Roadmap = serde_json::from_str(json).map_err(|e| format!("Not a roadmap file: {e}"))?;
        rm.validate()?;
        Ok(rm)
    }

    fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("Roadmap has no id".into());
        }
        if self.title.trim().is_empty() {
            return Err("Roadmap has no title".into());
        }
        let weeks = self.weeks();
        if weeks.is_empty() {
            return Err("Roadmap has no weeks".into());
        }
        let mut seen = std::collections::BTreeSet::new();
        for w in &weeks {
            if w.week.n == 0 || !seen.insert(w.week.n) {
                return Err(format!("Week numbers must be unique and start at 1 (problem at {})", w.week.n));
            }
        }
        Ok(())
    }

    /// All weeks in roadmap order.
    pub fn weeks(&self) -> Vec<WeekRef<'_>> {
        self.months
            .iter()
            .enumerate()
            .flat_map(|(mi, m)| m.weeks.iter().map(move |w| WeekRef { month: mi, week: w }))
            .collect()
    }

    pub fn week(&self, n: u32) -> Option<WeekRef<'_>> {
        self.weeks().into_iter().find(|w| w.week.n == n)
    }

    pub fn routine_for(&self, iso_weekday: u32) -> Option<&Routine> {
        self.routine.iter().find(|r| r.days.contains(&iso_weekday))
    }

    pub fn is_critical(&self, n: u32) -> bool {
        self.fall_behind.critical_weeks.contains(&n)
    }

    pub fn is_skippable(&self, n: u32) -> bool {
        self.fall_behind.skippable_weeks.contains(&n)
    }
}

impl Week {
    pub fn topic_count(&self) -> usize {
        self.groups.iter().map(|g| g.items.len()).sum()
    }

    pub fn topic_key(&self, group: usize, item: usize) -> String {
        format!("w{}.g{}.i{}", self.n, group, item)
    }

    pub fn topic_keys(&self) -> Vec<String> {
        let mut keys = Vec::new();
        for (gi, g) in self.groups.iter().enumerate() {
            for ii in 0..g.items.len() {
                keys.push(self.topic_key(gi, ii));
            }
        }
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_roadmap_parses() {
        let rm = Roadmap::default_roadmap();
        assert_eq!(rm.months.len(), 3);
        assert_eq!(rm.weeks().len(), 12);
        assert_eq!(rm.projects.len(), 4);
        assert!(rm.is_skippable(8));
        assert!(rm.is_critical(6));
        assert!(!rm.week(12).unwrap().week.ship);
        assert!(rm.week(1).unwrap().week.ship);
        for w in rm.weeks() {
            assert!(!w.week.links.is_empty());
            assert!(w.week.links.iter().all(|l| l.url.starts_with("https://")));
        }
        assert_eq!(rm.routine_for(6).unwrap().kind, "build");
    }

    #[test]
    fn rejects_bad_roadmaps() {
        assert!(Roadmap::parse("{}").is_err());
        assert!(Roadmap::parse("not json").is_err());
        assert!(Roadmap::parse(r#"{"id":"x","title":"t","months":[{"weeks":[{"n":1},{"n":1}]}]}"#).is_err());
        assert!(Roadmap::parse(r#"{"id":"x","title":"t","months":[{"weeks":[{"n":1},{"n":2}]}]}"#).is_ok());
    }
}
