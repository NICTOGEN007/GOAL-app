# Roadmap Tracker

An Android app for following a week-by-week learning roadmap. It ships with two
roadmaps built in and can load others from a JSON file. You can switch between
them in Settings; the one you leave pauses and carries on where it stopped.

The UI and all logic are Rust ([Slint](https://slint.dev) for the interface,
drawn on the GPU, no webview). A small Java layer provides what Android only
offers to Java: notifications, the home-screen widget and the file picker.

![Onboarding, Today, Roadmap and a week's detail](docs/preview-1.png)

![Projects, Outreach, Progress and the end-of-week celebration](docs/preview-2.png)

## What it does

- **Today**: the current week, what today's block is (learn / rest / build /
  polish), a focus timer, quick time logging and hours against the weekly budget.
- **Roadmap**: every week with its topics as a checklist, the build for the
  week, the GitHub push, the "learn from" links and your notes.
- **Projects**: the portfolio projects, each with its stages, plus a
  strip showing which weeks ended with a push.
- **Outreach** (called **Applications** in the internship roadmap): a counter
  toward the target and a log of who you contacted and where each one stands.
  An entry can have a deadline; Today shows a line for open entries due within
  a week.
- **Progress**: overall and per-month progress, the month-end checkpoints,
  "can you explain it" self-ratings and the end goals.
- **Exam mode** pauses the plan and moves every later week back.
- **Roadmaps**: Settings lists every roadmap with its progress. Tap one to
  switch to it.
- **Falling behind**: the app offers to defer Week 8 or add a catch-up week.
  It never offers to skip Weeks 5–7 or 12.
- **Weekly streak**: a week counts when something was pushed. Rest days and
  exam weeks do not break it.
- **Reminders**: one notification a day at a time you choose. None on rest
  days or in exam mode.
- **Home-screen widget**: week, today's block and progress.
- **GitHub check**: with your username set, it looks at your public repos and
  offers this week's push so you only have to tap it.
- **Backup**: export everything to one JSON file and import it again.

Everything is stored on the phone. The only network request is the optional
GitHub check, which sends nothing but your username to `api.github.com`.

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

`tools/seed_demo.py <dir>` writes sample progress and `tools/shots.sh <data dir>
<out dir>` renders the tour without a display (needs `xvfb`).

### Tests

```bash
cargo test
```

The tests cover the schedule logic (exam pauses, catch-up weeks, deferrals,
streaks, falling behind), switching and pausing roadmaps, the bundled roadmaps,
deadlines, saving and loading, backups, and the GitHub reply parser.

## Bundled roadmaps

| File | Roadmap |
| --- | --- |
| `assets/roadmap.json` | AI Freelancing Roadmap, Months 1–3: 12 weeks to a first paid AI-integration client. The default. |
| `assets/internship-2027.json` | Summer Internship 2027, Dec 2026 – May 2027: 20 weeks of DSA in Python, two deployed projects and 100 applications. Its tracker tab is **Applications**. |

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

## Loading another roadmap

Settings, Import a file accepts a roadmap JSON as well as a backup. The roadmap
is added to the list and opened.

`assets/roadmap.json` and `assets/internship-2027.json` are the references. The shape, with only `id`, `title` and
at least one week required:

```json
{
  "id": "my-roadmap",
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
          "build": "What to build",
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
with a GitHub push. Week numbers must be unique.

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
| `ui/*.slint` | Screens and widgets |
| `android/` | Gradle project: activity, reminder, widget, resources |

## Licences

- Slint is available under GPLv3, or under its Royalty-free Desktop, Mobile,
  and Web Applications licence, which asks for attribution. The Settings
  screen shows the "Made with Slint" widget for that reason.
- Fonts: Inter and Space Grotesk (SIL Open Font License).
- Icons: Lucide (ISC).
