# Roadmap Tracker

An Android app for following a week-by-week learning roadmap. It ships with
four roadmaps built in and can load others from a JSON file. You follow one
**major** roadmap and can run one smaller **minor** roadmap next to it. You can
switch either in Settings; the one you leave pauses and carries on where it
stopped.

The UI and all logic are Rust ([Slint](https://slint.dev) for the interface,
drawn on the GPU, no webview). A small Java layer provides what Android only
offers to Java: notifications, the home-screen widget and the file picker.

![Onboarding, Today, Roadmap and a week's detail](docs/preview-1.png)

![Projects, Outreach, Progress and the end-of-week celebration](docs/preview-2.png)

## What it does

The tabs are **Today, Roadmap, DSA, Applications (Outreach in the freelancing
roadmap) and Progress**.

- **Today**: a short page. A greeting, your DSA streak and today's solves as two
  big tiles, the next problem with **Solve** (opens LeetCode) and **Done**, a
  compact card for the current week (progress ring, Build, Push and DSA chips),
  today's block with a focus timer, and a card only when something is due or you
  are behind. Topics are on the week page and the hours chart is under Progress.
- **Roadmap**: the portfolio projects as a row of cards you swipe through (tap a
  step to tick it), then every week as a compact card. Open a week for its topics
  as a checklist, the build, the GitHub push, the "learn from" links and your notes.
- **Outreach** (called **Applications** in the internship roadmap): a counter
  toward the target and a log of who you contacted and where each one stands.
  An entry can have a deadline; Today shows a line for open entries due within
  a week.
- **Progress**: overall and per-month progress, hours against the weekly budget,
  which weeks ended with a push, the month-end checkpoints, "can you explain it"
  self-ratings and the end goals.
- **Exam mode** pauses the plan and moves every later week back.
- **Roadmaps**: Settings lists every roadmap with its progress. Tap one to
  switch to it.
- **Minor roadmap**: a smaller roadmap, a few hours a week, runs next to the
  major one. It gets a card on Today, a toggle on the Roadmap tab and a section
  on Progress. See [Major and minor roadmaps](#major-and-minor-roadmaps).
- **Falling behind**: the app offers to defer Week 8 or add a catch-up week.
  It never offers to skip Weeks 5–7 or 12.
- **Weekly streak**: a week counts when something was pushed. Rest days and
  exam weeks do not break it.
- **Reminders**: one notification a day at a time you choose. None on rest
  days or in exam mode.
- **Home-screen widget**: week, today's block and progress.
- **GitHub check**: with your username set, it looks at your public repos and
  offers this week's push so you only have to tap it.
- **DSA**: a log of the problems you solve, kept apart from the roadmaps. It
  has seven problem sheets, ticks problems for you from your LeetCode account
  and counts a daily streak. See [DSA log](#dsa-log).
- **Backup**: export everything to one JSON file and import it again. The file
  holds the roadmap, its progress and the DSA log, never the LeetCode login.

Everything is stored on the phone. The network requests are the optional
GitHub check, which sends nothing but your username to `api.github.com`, and
the optional LeetCode sync, which talks only to `leetcode.com`.

## Install

Build the APK (see below), copy it to the phone and open it. Android will ask you to
allow installing from that source. It needs Android 8 or newer on a 64-bit ARM
phone, which covers nearly every phone sold since 2017.

To add the widget: long-press the home screen, choose Widgets, find "Roadmap".

## Build it yourself

You need Rust, a JDK (17 or newer) and the Android SDK with an NDK.

```bash
rustup target add aarch64-linux-android
```

```bash
cargo install cargo-ndk
```

```bash
export ANDROID_HOME=~/Android/Sdk
```

```bash
export ANDROID_NDK_HOME=$ANDROID_HOME/ndk/27.2.12479018
```

```bash
./build-android.sh release
```

The APK lands in `android/app/build/outputs/apk/release/`. With the phone
connected over USB:

```bash
adb install -r android/app/build/outputs/apk/release/app-release.apk
```

Other CPU types: `ABIS="arm64-v8a x86_64" ./build-android.sh` (add the matching
`rustup target` first).

The APK is signed with `android/local.keystore`. The file is not in the
repository: the build script creates one the first time it runs. Keep that
file, because Android only installs an update over an existing install when
both are signed with the same key. With a different key you have to uninstall
first, so export a backup from Settings before doing that.

### Run on the desktop

The same UI runs as a desktop window, which is the quick way to work on it:

```bash
cargo run
```

Useful environment variables:

| Variable | Effect |
| --- | --- |
| `ROADMAP_DATA_DIR` | Where state is kept (default `~/.local/share/roadmap-tracker`) |
| `ROADMAP_TODAY=2026-11-12` | Pretend it is this date |
| `ROADMAP_SHOTS=<dir>` | Play a scripted tour and save a PNG of each screen |
| `ROADMAP_SHOTS_SCRIPT` | A custom tour, e.g. `wait:800;tab:2;wait:1500;shot:dsa;scroll:-600;quit` (steps: `wait`, `shot`, `tab`, `page`, `week`, `sheet`, `scroll`, `tap`, `size`) |

For design work without a window, a headless renderer draws the app with
Slint's software renderer at the phone's size (412 x 915 dp, scale 2) and plays
the same tour:

```bash
cargo build --features preview --bin roadmap-preview
```

```bash
ROADMAP_SHOTS=out ROADMAP_SHOTS_SCRIPT='wait:1500;shot:today;tab:2;wait:1500;shot:dsa;quit' target/debug/roadmap-preview
```

It does not draw the hard edges under buttons and tiles (the software renderer
skips shadows), so check those on a phone.

`tools/seed_demo.py <dir>` writes sample progress and `tools/shots.sh <data dir>
<out dir>` renders the tour without a display (needs `xvfb`).

### Tests

```bash
cargo test
```

The tests cover the schedule logic (exam pauses, catch-up weeks, deferrals,
streaks, falling behind), switching and pausing roadmaps, the bundled roadmaps,
deadlines, saving and loading, backups (and that the LeetCode login is never in
one), the GitHub reply parser, the problem sheets (sizes, no unknown or
repeated problems), the DSA log (fresh start, streak, merging manual and synced
solves, week goals) and the LeetCode sync against recorded replies.

## Bundled roadmaps

| File | Roadmap |
| --- | --- |
| `assets/roadmap.json` | AI Freelancing Roadmap, Months 1–3: 12 weeks to a first paid AI-integration client. The default. |
| `assets/internship-2027.json` | Summer Internship 2027, Dec 2026 – May 2027: 20 weeks of DSA in Python, two deployed projects and 100 applications. Its tracker tab is **Applications**. Weeks carry a DSA goal. |
| `assets/devops-minor.json` | Servers & DevOps, a **minor** roadmap: 7 weeks at 4–6 hours a week, from Linux and networking through Docker, Compose and Redis to a Flask + Redis app on your own VPS, deployed from GitHub by Dokploy with a domain and HTTPS. |
| `assets/finetune-minor.json` | Fine-Tuning LLMs, a **minor** roadmap: 16 weeks at 5–6 hours a week, from PyTorch and a tiny GPT through the Hugging Face stack and QLoRA to your own dataset and training script, an eval against the base model and a GGUF model running in Ollama. Model-agnostic, with Qwen as the worked example. |

## The look

One theme, playful and colourful: a dark indigo base with candy colours (pink,
yellow, sky, mint, grape, orange), big rounded cards, chunky buttons with a
darker edge that sink when pressed, and the Nunito font. Things move: cards
spring in when a page opens, rings fill with a little overshoot, counters roll
up, the streak flame flickers, ticks pop, the active tab bounces and a
celebration throws confetti. Animations only run while they are on screen, so an
idle app does not redraw.

Every page has a solid band behind the status bar and under the floating tab
bar, so nothing shows through at the edges.

## DSA log

The DSA tab is one log shared by every roadmap, so switching roadmaps does not
touch it. It **starts from zero**: the day it is first created is the fresh
start, and only problems solved from that day on count. Resetting it in
Settings moves the fresh start to today.

- **The tab**: a LeetCode card (your name, when it last synced, a Sync button,
  and how many Easy, Medium and Hard problems you have solved since the fresh
  start, or a Log in button), a row of sheet chips with solved counts, a ring and
  difficulty bars for the sheet you picked, one coloured tile per pattern that
  opens into its problems, and a 16-week heatmap. Each problem row has a tick,
  its difficulty, a **NeetCode video** button where one exists and a LeetCode
  button (rows for problems that are not on LeetCode open their own link).
- **Streak**: days in a row with at least one solved problem. There is no upper
  daily goal. A day without a solve yet does not break the streak until the day
  is over.
- **Sheets**: tap a sheet, then a pattern to open its problems. Tick a problem
  by hand, or let the sync do it. Each problem has a LeetCode link and, where
  one exists, a video.
- **Week goals**: the internship roadmap's weeks name DSA patterns and a target
  (`dsa` and `dsaTarget` on a week; no `dsa` means any problem). Today and the
  week page show the solves dated inside that plan week. This count is shown on
  its own and is not part of the week's checklist progress.

| Sheet | Problems | Source |
| --- | --- | --- |
| NeetCode 150 | 150 | NeetCode's list, in NeetCode's order, by pattern |
| Blind 75 | 75 | NeetCode's Blind 75 filter, by pattern |
| NeetCode All | 450 | The whole NeetCode list (includes 30 JavaScript problems) |
| Grind 75 | 75 | The Tech Interview Handbook's default plan (8 weeks, 8 hours a week), in 8 weeks |
| LeetCode 75 | 75 | LeetCode's study plan of that name |
| Top Interview 150 | 150 | LeetCode's study plan of that name |
| Striver SDE Sheet | 179 | takeUforward's current Striver sheet (its page now says "Striver's 180"; the older list had 191) |

Nothing is hand-compiled except the difficulty of the 35 Striver problems that
are not on LeetCode (marked "tick by hand" in the app); those 35 are my rough
judgement, **verify** them if it matters. The 2 Striver entries that repeat a
LeetCode problem (Power Set, and cycle detection in a directed graph) are
also by-hand entries, so the sheet keeps its 179 rows. `tools/build_sheets.py`
builds `assets/dsa/sheets.json` from the files in `tools/sheet_sources/`; each
file's origin is in the script's header.

### LeetCode sync

LeetCode has no official API for this. The sync uses the requests LeetCode's
own website makes, so it can break when LeetCode changes them. Log in under
**DSA** or Settings: LeetCode's own sign-in page opens inside the app (email
and GitHub sign-in work; Google blocks sign-in inside apps). The app then reads
your accepted submissions since the fresh start and ticks those problems.

- It runs when the app starts, when you come back to it (at most once every 10
  minutes by itself) and when you tap **Sync now**.
- If the login has expired it falls back to the public list of your last 20
  accepted submissions and says "Log in again for a full sync".
- **Privacy**: the login cookie is kept in one private file on the phone,
  `leetcode_session`, and sent only to `leetcode.com` (redirects are not
  followed). It is kept out of Android's backups (`backup_rules.xml`,
  `data_extraction_rules.xml`) and out of the exported backup file, and it is
  never shown or logged. Log out deletes it and clears the sign-in page's
  cookies.

## Switching and pausing roadmaps

Settings starts with a **Roadmaps** list: the built-in roadmaps and any you have
imported, each with its progress and a chip saying **Active**, **Paused · since
30 Nov** or **Not started**. Tap one that is not active and confirm to switch.

- Progress is kept separately for each roadmap.
- A roadmap you leave **pauses**. When you come back, the weeks you were away
  are recorded as paused weeks, so the plan resumes on the same plan week, the
  streak is unchanged and nothing shows as behind. Its later weeks move back by
  the time you were away, the same way exam mode works.
- A roadmap that has not started yet, or is in exam mode, has nothing to pause.
- Imported roadmaps are saved in a `roadmaps` folder, so they stay in the list
  after you switch away. Built-in roadmaps always come from the app itself.

## Major and minor roadmaps

Every roadmap is a **major** one (the default) or a **minor** one (`"kind": "minor"`
in its JSON). One major roadmap runs at a time, and one minor roadmap can run
next to it. Neither pauses the other.

- Settings lists **Major roadmaps** and **Minor roadmaps** apart. Tap a minor
  one to run it: Week 1 starts this week, or next week from Thursday on. Tap
  the running one to stop it. A minor you stop or replace pauses and resumes
  on the same week, like a major one. Two minors ship with the app (Servers &
  DevOps and Fine-Tuning LLMs). Only one runs at a time: tapping the other
  one pauses the running one at its week and starts or resumes the other, and
  a running focus timer logs its time first. The major roadmap is not touched.
- **Today** shows a card for the minor: its week, progress, what its routine
  asks for today, the next three topics to tick, and its own focus timer. One
  timer runs at a time; starting one stops the other and logs its time.
- The **Roadmap** tab gets a toggle between the major and the minor roadmap.
  The minor's weeks open on the same week pages.
- **Progress** shows the minor's overall progress, hours, shipped weeks and
  hours this week against its budget.
- **Exam mode** pauses both. The DSA log, the tracker tab, reminders and the
  GitHub username belong to the major roadmap. The daily reminder adds a line
  for the minor on days its routine has something planned.
- A backup holds the minor and its progress too. Backups from before 0.4.0
  have none and leave the running minor alone.

## Loading another roadmap

Settings, Import a file accepts a roadmap JSON as well as a backup. The roadmap
is added to the list and opened. A roadmap with `"kind": "minor"` runs as your
minor roadmap instead.

`assets/roadmap.json`, `assets/internship-2027.json`, `assets/devops-minor.json` and `assets/finetune-minor.json` are the references. The shape, with only `id`, `title` and
at least one week required:

```json
{
  "id": "my-roadmap",
  "kind": "major",
  "title": "My roadmap",
  "subtitle": "Spring term",
  "overview": "One sentence about the goal.",
  "rule": "A rule to keep in view.",
  "budget": { "minHours": 8, "maxHours": 10 },
  "routine": [
    { "days": [1, 2, 3], "kind": "learn", "title": "Learn", "detail": "Read and code along", "hours": 2, "label": "~2 h" },
    { "days": [6], "kind": "build", "title": "Build", "detail": "Build the week's project", "hours": 3, "label": "3 h" }
  ],
  "outcomes": ["What you will have at the end"],
  "projectStages": ["Built", "Deployed"],
  "projects": [{ "id": "p1", "week": 2, "title": "First project", "desc": "What it is" }],
  "profiles": ["GitHub profile"],
  "outreach": { "target": 20, "fromMonth": 1, "channels": ["Email", "LinkedIn"], "tab": "Applications", "unit": "applications" },
  "fallBehind": { "text": "Advice shown when behind.", "skippableWeeks": [3], "criticalWeeks": [1] },
  "months": [
    {
      "title": "Month one",
      "goal": "What this month is for.",
      "checkpoint": "What you can do by the end.",
      "explain": ["A concept"],
      "checks": ["Something to verify"],
      "weeks": [
        {
          "n": 1,
          "title": "Week title",
          "groups": [{ "title": "Group", "items": ["Topic one", "Topic two"] }],
          "build": "What to build, in one sentence",
          "detail": "Optional longer text, shown only on the week page.",
          "dsa": ["Arrays & Hashing", "Two Pointers"],
          "dsaTarget": 20,
          "project": "p1",
          "ship": true,
          "links": [{ "label": "Docs", "url": "https://example.com" }]
        }
      ]
    }
  ],
  "courses": [{ "label": "A course", "url": "https://example.com", "covers": "What it covers", "weeks": "1–2" }]
}
```

`days` uses 1 for Monday through 7 for Sunday. `kind` is one of `learn`,
`rest`, `build`, `polish`. Set `"ship": false` on a week that does not end
with a GitHub push. Week numbers must be unique. `dsa` lists DSA patterns
(names as in the NeetCode sheets) and `dsaTarget` how many problems to solve
in them during the week; an empty `dsa` counts any problem, and no `dsaTarget`
means no DSA goal. Keep checklist items short (about 60 characters) and put
the longer text in `detail`.

### The tracker tab

`outreach` sets up the fifth tab. Only `target`, `fromMonth` and `channels` are
needed; it is called Outreach and counts messages unless you say otherwise. All
the wording can be changed, and anything left out keeps the freelancing text:

| Field | Default | Used for |
| --- | --- | --- |
| `tab` | `Outreach` | Tab label and page title |
| `eyebrow` | `GET CLIENTS` | Small heading above the title |
| `unit` | `messages` | What is counted, plural (`applications`) |
| `statuses` | `Sent, Replied, Call, Won, Closed` | Five states. The fourth is the success state and the fifth means closed |
| `statLabels` | `Replied, Calls, Won` | The three counters under the ring |
| `goal` | `First paid client` | The one thing the roadmap is for. Shows as a card, and a celebration when reached |
| `goalDone` | `The goal of the whole roadmap.` | Text of that card once reached |
| `goalLine` | `A paid client, even a small one` | The goal's line on the Progress tab |
| `progressLabel` | `Personalised outreach messages` | The count's line on the Progress tab |
| `noteTitle` | `PRICING STARTING POINT` | Heading of the note card (its text is `pricing`, with `tip` under it) |
| `who` | `Who did you message?` | Placeholder of the first field when logging an entry |
| `pitch` | `{target}+ tailored messages, then one paid client.` | Subtitle of the page. `{target}` becomes the target |

Each entry can also carry a `deadline` in the backup JSON (`"deadline":
"2026-12-04"`). In the app, type it in the Log sheet or with Deadline on an
entry: `2026-12-04`, `4 Dec` or `Dec 4`. Without a year it means the next time
that day comes round. Open entries (not an offer or closed) show a **Due 4 Dec**
chip, and Today mentions the ones due within a week.

## Layout

| Path | What is there |
| --- | --- |
| `assets/roadmap.json`, `assets/internship-2027.json` | The built-in roadmaps |
| `src/roadmap.rs` | Roadmap format |
| `src/state.rs` | Progress, saving, backups |
| `src/plan.rs` | Schedule logic and its tests |
| `src/vm.rs` | Turns data into what the screens show; writes the reminder/widget schedule |
| `src/lib.rs` | Action handlers connecting UI and data |
| `src/platform.rs` | Android (JNI) and desktop differences |
| `src/github.rs` | GitHub push check |
| `src/dsa.rs` | DSA log, problem sheets, streak and week goals |
| `src/leetcode.rs` | LeetCode login file and sync |
| `src/vm_dsa.rs` | What the DSA screens show |
| `assets/dsa/sheets.json`, `tools/build_sheets.py` | The problem sheets and what builds them |
| `ui/*.slint` | Screens and widgets |
| `android/` | Gradle project: activity, reminder, widget, resources |

## Licences

- GOAL's own code is released under the [MIT License](LICENSE). The third-party items below keep their own licences.
- Slint is available under GPLv3, or under its Royalty-free Desktop, Mobile,
  and Web Applications licence, which asks for attribution. The Settings
  screen shows the "Made with Slint" widget for that reason.
- Font: Nunito (SIL Open Font License; the four static weights in `assets/fonts` were cut from the variable font in google/fonts).
- Problem lists: NeetCode (MIT), LeetCode's public study plans, the Tech
  Interview Handbook's Grind 75 and takeUforward's Striver sheet. Titles and
  links only.
- Icons: Lucide (ISC).
