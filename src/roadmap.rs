//! Roadmap definition. The whole app is driven by this data, so another
//! roadmap can be loaded by supplying a JSON file with the same shape.

use serde::{Deserialize, Serialize};

pub const DEFAULT_ROADMAP: &str = include_str!("../assets/roadmap.json");
pub const INTERNSHIP_ROADMAP: &str = include_str!("../assets/internship-2027.json");
pub const DEVOPS_ROADMAP: &str = include_str!("../assets/devops-minor.json");
pub const FINETUNE_ROADMAP: &str = include_str!("../assets/finetune-minor.json");

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Roadmap {
    pub id: String,
    /// `major` (the default) or `minor`. One major runs at a time, and one
    /// minor can run next to it.
    pub kind: String,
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

/// The tracker tab. Built for outreach messages, but the wording can be
/// changed to track something else (applications, say). Every wording field
/// falls back to the outreach text, so older roadmaps look the same.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct OutreachCfg {
    pub target: u32,
    pub from_month: u32,
    pub channels: Vec<String>,
    /// Text of the note card (pricing, where to apply, ...).
    pub pricing: String,
    pub tip: String,
    /// Navigation label and page title.
    pub tab: String,
    /// Small heading above the title.
    pub eyebrow: String,
    /// What is being counted, plural: "messages".
    pub unit: String,
    /// Five statuses. Index 3 is the success state, index 4 is closed.
    pub statuses: Vec<String>,
    /// Labels for the three counters under the ring (statuses 1+, 2+, 3).
    pub stat_labels: Vec<String>,
    /// The thing the whole roadmap is aiming for.
    pub goal: String,
    pub goal_done: String,
    /// One line on the Progress screen for the goal.
    pub goal_line: String,
    /// One line on the Progress screen for the count.
    pub progress_label: String,
    pub note_title: String,
    /// Placeholder of the first field when logging an entry.
    pub who: String,
    /// Subtitle of the tracker page. `{target}` is replaced by the target.
    pub pitch: String,
}

impl Default for OutreachCfg {
    fn default() -> Self {
        OutreachCfg {
            target: 0,
            from_month: 1,
            channels: vec!["Email".into(), "LinkedIn".into()],
            pricing: String::new(),
            tip: String::new(),
            tab: "Outreach".into(),
            eyebrow: "GET CLIENTS".into(),
            unit: "messages".into(),
            statuses: ["Sent", "Replied", "Call", "Won", "Closed"].map(String::from).to_vec(),
            stat_labels: ["Replied", "Calls", "Won"].map(String::from).to_vec(),
            goal: "First paid client".into(),
            goal_done: "The goal of the whole roadmap.".into(),
            goal_line: "A paid client, even a small one".into(),
            progress_label: "Personalised outreach messages".into(),
            note_title: "PRICING STARTING POINT".into(),
            who: "Who did you message?".into(),
            pitch: "{target}+ tailored messages, then one paid client.".into(),
        }
    }
}

impl OutreachCfg {
    /// Exactly five status names, filling gaps from the defaults.
    pub fn status_names(&self) -> Vec<String> {
        fill(&self.statuses, &OutreachCfg::default().statuses)
    }

    /// Exactly three counter labels, filling gaps from the defaults.
    pub fn stat_names(&self) -> Vec<String> {
        fill(&self.stat_labels, &OutreachCfg::default().stat_labels)
    }

    /// "message" for "messages".
    pub fn unit_singular(&self) -> String {
        let unit = self.unit.trim();
        unit.strip_suffix('s').unwrap_or(unit).to_string()
    }

    /// "a message" / "an application".
    pub fn unit_with_article(&self) -> String {
        let one = self.unit_singular();
        let article = if one.chars().next().is_some_and(|c| "aeiouAEIOU".contains(c)) { "an" } else { "a" };
        format!("{article} {one}")
    }

    /// What gets sent each week: "outreach messages", "applications".
    pub fn weekly_noun(&self) -> String {
        let tab = self.tab.trim().to_lowercase();
        if tab == self.unit.trim().to_lowercase() {
            self.unit.trim().to_string()
        } else {
            format!("{tab} {}", self.unit.trim())
        }
    }

    pub fn pitch_text(&self) -> String {
        self.pitch.replace("{target}", &self.target.to_string())
    }
}

/// `names` with blanks and missing entries taken from `fallback`.
fn fill(names: &[String], fallback: &[String]) -> Vec<String> {
    fallback
        .iter()
        .enumerate()
        .map(|(i, d)| names.get(i).map(|n| n.trim()).filter(|n| !n.is_empty()).unwrap_or(d).to_string())
        .collect()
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
    /// One short sentence about the week's build.
    pub build: String,
    /// Longer text for the week page: the details behind the checklist.
    pub detail: String,
    /// DSA patterns (names as in the DSA sheets, for example "Two Pointers")
    /// whose solves count toward `dsa_target`. Empty means any problem.
    pub dsa: Vec<String>,
    /// Problems to solve during the week. 0 means the week has no DSA goal.
    pub dsa_target: u32,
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
            detail: String::new(),
            dsa: Vec::new(),
            dsa_target: 0,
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

/// Every roadmap that ships with the app, the default one first.
pub fn builtins() -> Vec<Roadmap> {
    [DEFAULT_ROADMAP, INTERNSHIP_ROADMAP, DEVOPS_ROADMAP, FINETUNE_ROADMAP].iter().map(|json| Roadmap::parse(json).expect("bundled roadmap is valid")).collect()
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

    /// A minor runs next to the major one and never takes its place.
    pub fn is_minor(&self) -> bool {
        self.kind.trim().eq_ignore_ascii_case("minor")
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
        if !matches!(self.kind.trim().to_ascii_lowercase().as_str(), "" | "major" | "minor") {
            return Err(format!("Roadmap kind must be \"major\" or \"minor\", not \"{}\"", self.kind));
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
    fn all_builtins_parse() {
        let all = builtins();
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].id, "ai-freelancing-m1-3");
        assert_eq!(all[1].id, "summer-internship-2027");
        assert_eq!(all[2].id, "servers-devops-minor");
        assert_eq!(all[3].id, "llm-finetuning-minor");
        assert_eq!(all.iter().map(|r| r.is_minor()).collect::<Vec<_>>(), [false, false, true, true]);
    }

    #[test]
    fn devops_minor_is_complete() {
        let rm = Roadmap::parse(DEVOPS_ROADMAP).unwrap();
        assert!(rm.is_minor());
        let weeks = rm.weeks();
        assert_eq!(weeks.iter().map(|w| w.week.n).collect::<Vec<u32>>(), (1..=7).collect::<Vec<u32>>());
        for w in &weeks {
            assert!((2..=3).contains(&w.week.groups.len()), "week {} has {} groups", w.week.n, w.week.groups.len());
            assert!((2..=4).contains(&w.week.links.len()), "week {} has {} links", w.week.n, w.week.links.len());
            assert!(!w.week.build.is_empty() && !w.week.detail.is_empty());
            assert!(w.week.links.iter().all(|l| l.url.starts_with("https://") && !l.label.is_empty()));
            assert_eq!(w.week.dsa_target, 0);
        }
        assert!(rm.courses.iter().all(|c| c.url.starts_with("https://")));
        assert!(rm.projects.iter().all(|p| rm.week(p.week).is_some()));
        assert!(rm.is_skippable(5) && rm.is_critical(1) && rm.is_critical(6));
        assert_eq!(rm.outreach.target, 0);
        // Redis is only ever shown bound to this machine.
        let text = serde_json::to_string(&rm).unwrap();
        assert!(text.contains("-p 127.0.0.1:6379:6379"));
        assert!(!text.contains("-p 6379:6379"));
        assert!(text.contains("2 GB") && text.contains("30 GB"), "Dokploy's requirements are stated");
    }

    #[test]
    fn finetune_minor_is_complete() {
        let rm = Roadmap::parse(FINETUNE_ROADMAP).unwrap();
        assert!(rm.is_minor());
        assert_eq!(rm.id, "llm-finetuning-minor");
        assert_eq!(rm.months.len(), 4);
        assert!(rm.months.iter().all(|m| m.weeks.len() == 4 && !m.goal.is_empty() && !m.checkpoint.is_empty() && !m.explain.is_empty() && !m.checks.is_empty()));
        let weeks = rm.weeks();
        assert_eq!(weeks.iter().map(|w| w.week.n).collect::<Vec<u32>>(), (1..=16).collect::<Vec<u32>>());
        for w in &weeks {
            assert!((2..=3).contains(&w.week.groups.len()), "week {} has {} groups", w.week.n, w.week.groups.len());
            assert!((2..=4).contains(&w.week.links.len()), "week {} has {} links", w.week.n, w.week.links.len());
            assert!(w.week.groups.iter().all(|g| !g.title.is_empty() && !g.items.is_empty()));
            assert!(!w.week.build.is_empty() && !w.week.detail.is_empty());
            assert!(w.week.links.iter().all(|l| l.url.starts_with("https://") && !l.label.is_empty()));
            assert_eq!(w.week.dsa_target, 0);
        }
        assert!(rm.courses.iter().all(|c| c.url.starts_with("https://")));
        assert_eq!((rm.budget.min_hours, rm.budget.max_hours), (5.0, 6.0));
        // Two learn days and a lab day, 5.5 h; every other day belongs to the major.
        let hours: f32 = (1..=7).map(|d| rm.routine_for(d).map_or(0.0, |r| r.hours)).sum();
        assert_eq!(hours, 5.5);
        assert!((1..=7).all(|d| rm.routine_for(d).is_some()));
        assert_eq!(rm.routine_for(2).unwrap().detail, "No minor today. Your major roadmap comes first");
        assert_eq!(rm.project_stages.len(), 6);
        assert_eq!(rm.projects.len(), 1);
        assert!(rm.projects.iter().all(|p| rm.week(p.week).is_some()) && rm.projects[0].week == 16);
        assert!(rm.is_skippable(12) && !rm.is_skippable(13));
        assert!([4, 9, 10].iter().all(|&n| rm.is_critical(n)));
        assert!(rm.fall_behind.skippable_weeks.iter().chain(&rm.fall_behind.critical_weeks).all(|&n| rm.week(n).is_some()));
        assert_eq!(rm.outreach.target, 0);
        // Model-agnostic, with Qwen as the worked example, and no personal hardware.
        let text = serde_json::to_string(&rm).unwrap();
        for word in ["Qwen2.5-0.5B-Instruct", "Qwen3-1.7B", "Llama", "Gemma", "Mistral", "QLoRA", "Q4_K_M", "Modelfile", "about 8 GB"] {
            assert!(text.contains(word), "missing {word}");
        }
        for word in ["RTX", "GTX", "CachyOS", "Goal Monitor"] {
            assert!(!text.contains(word), "{word} is personal");
        }
    }

    #[test]
    fn roadmaps_are_major_unless_they_say_otherwise() {
        let old = Roadmap::parse(r#"{"id":"x","title":"t","months":[{"weeks":[{"n":1}]}]}"#).unwrap();
        assert!(!old.is_minor());
        assert!(!Roadmap::default_roadmap().is_minor());
        assert!(Roadmap::parse(r#"{"id":"x","title":"t","kind":"Minor","months":[{"weeks":[{"n":1}]}]}"#).unwrap().is_minor());
        assert!(Roadmap::parse(r#"{"id":"x","title":"t","kind":"side","months":[{"weeks":[{"n":1}]}]}"#).is_err());
    }

    #[test]
    fn internship_roadmap_is_complete() {
        let rm = Roadmap::parse(INTERNSHIP_ROADMAP).unwrap();
        assert_eq!(rm.months.len(), 5);
        let weeks = rm.weeks();
        assert_eq!(weeks.len(), 20);
        let numbers: Vec<u32> = weeks.iter().map(|w| w.week.n).collect();
        assert_eq!(numbers, (1..=20).collect::<Vec<u32>>());
        for w in &weeks {
            assert!((2..=4).contains(&w.week.groups.len()), "week {} has {} groups", w.week.n, w.week.groups.len());
            assert!((2..=4).contains(&w.week.links.len()), "week {} has {} links", w.week.n, w.week.links.len());
            assert!(!w.week.build.is_empty());
            assert!(w.week.links.iter().all(|l| l.url.starts_with("https://") && !l.label.is_empty()));
            assert_eq!(w.week.ship, w.week.n != 20, "only week 20 has no push");
        }
        assert!(rm.courses.iter().all(|c| c.url.starts_with("https://")));
        assert_eq!(rm.projects.len(), 2);
        assert!(rm.projects.iter().all(|p| rm.week(p.week).is_some()));
        assert!(rm.is_skippable(15));
        assert!(rm.is_critical(16));
        assert_eq!(rm.budget.min_hours, 20.0);
        // The week-1 deadline items are there.
        let w1 = rm.week(1).unwrap().week;
        let text = w1.groups.iter().flat_map(|g| std::iter::once(&g.title).chain(g.items.iter())).cloned().collect::<Vec<_>>().join("\n");
        for needle in ["Student Researcher", "4 Dec 2026", "STEP", "40 companies", "heapq", "bisect", "Counter", "defaultdict", "deque"] {
            assert!(text.contains(needle), "week 1 should mention {needle}");
        }
    }

    #[test]
    fn tracker_wording_defaults_to_the_outreach_text() {
        // The freelancing roadmap says nothing about wording, so it gets the old strings.
        let cfg = Roadmap::default_roadmap().outreach;
        assert_eq!(cfg.tab, "Outreach");
        assert_eq!(cfg.eyebrow, "GET CLIENTS");
        assert_eq!(cfg.unit, "messages");
        assert_eq!(cfg.status_names(), ["Sent", "Replied", "Call", "Won", "Closed"]);
        assert_eq!(cfg.stat_names(), ["Replied", "Calls", "Won"]);
        assert_eq!(cfg.goal, "First paid client");
        assert_eq!(cfg.goal_done, "The goal of the whole roadmap.");
        assert_eq!(cfg.note_title, "PRICING STARTING POINT");
        assert_eq!(cfg.who, "Who did you message?");
        assert_eq!(cfg.pitch_text(), "50+ tailored messages, then one paid client.");
        assert_eq!(cfg.unit_with_article(), "a message");
        assert_eq!(cfg.weekly_noun(), "outreach messages");
        // An old import with only the original fields is the same.
        let old = Roadmap::parse(r#"{"id":"x","title":"t","outreach":{"target":5,"channels":["Email"]},"months":[{"weeks":[{"n":1}]}]}"#).unwrap();
        assert_eq!(old.outreach.tab, "Outreach");
        assert_eq!(old.outreach.status_names().len(), 5);
    }

    #[test]
    fn internship_tracker_uses_application_wording() {
        let cfg = Roadmap::parse(INTERNSHIP_ROADMAP).unwrap().outreach;
        assert_eq!(cfg.tab, "Applications");
        assert_eq!(cfg.eyebrow, "GET AN INTERNSHIP");
        assert_eq!(cfg.status_names(), ["Applied", "OA", "Interview", "Offer", "Rejected"]);
        assert_eq!(cfg.goal, "Internship offer");
        assert_eq!(cfg.target, 100);
        assert_eq!(cfg.unit_with_article(), "an application");
        assert_eq!(cfg.weekly_noun(), "applications");
    }

    #[test]
    fn short_status_lists_are_filled_in() {
        let rm = Roadmap::parse(r#"{"id":"x","title":"t","outreach":{"statuses":["A","","C"]},"months":[{"weeks":[{"n":1}]}]}"#).unwrap();
        assert_eq!(rm.outreach.status_names(), ["A", "Replied", "C", "Won", "Closed"]);
    }

    #[test]
    fn dsa_goal_fields_are_optional() {
        // A roadmap from before 0.3.0 has none of them.
        let old = Roadmap::parse(r#"{"id":"x","title":"t","months":[{"weeks":[{"n":1,"build":"b"}]}]}"#).unwrap();
        let week = old.week(1).unwrap().week;
        assert!(week.dsa.is_empty() && week.dsa_target == 0 && week.detail.is_empty());
        let new = Roadmap::parse(r#"{"id":"x","title":"t","months":[{"weeks":[{"n":1,"dsa":["Trees"],"dsaTarget":15,"detail":"More"}]}]}"#).unwrap();
        let week = new.week(1).unwrap().week;
        assert_eq!((week.dsa.as_slice(), week.dsa_target, week.detail.as_str()), (&["Trees".to_string()][..], 15, "More"));
        // The freelancing roadmap has no DSA goals.
        assert!(Roadmap::default_roadmap().weeks().iter().all(|w| w.week.dsa_target == 0));
    }

    #[test]
    fn rejects_bad_roadmaps() {
        assert!(Roadmap::parse("{}").is_err());
        assert!(Roadmap::parse("not json").is_err());
        assert!(Roadmap::parse(r#"{"id":"x","title":"t","months":[{"weeks":[{"n":1},{"n":1}]}]}"#).is_err());
        assert!(Roadmap::parse(r#"{"id":"x","title":"t","months":[{"weeks":[{"n":1},{"n":2}]}]}"#).is_ok());
    }
}
