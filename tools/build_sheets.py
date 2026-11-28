#!/usr/bin/env python3
"""Builds assets/dsa/sheets.json (the DSA problem sheets bundled with the app)
from the source files in tools/sheet_sources/.

Run it with isolated mode, it only reads JSON and never executes anything it
reads:

    python3 -I tools/build_sheets.py

Sources (all public, fetched on 2026-11-28; the files here are trimmed copies):

  neetcode.json          neetcode-gh/leetcode, .problemSiteData.json (MIT).
                         450 problems with the neetcode150 / blind75 flags,
                         the pattern, the YouTube id and the LeetCode id.
  grind_questions.json   The question list of grind75.pages.dev (the Tech
                         Interview Handbook's Grind 75 page). It holds 169
                         questions in priority order. The page's default view
                         (8 weeks x 8 hours) takes them in that order while
                         the time budget lasts, which gives 75, grouped into
                         weeks by the page's own rule. Re-done in grind_sheet().
  lc_study_plans.json    LeetCode's public study plans "leetcode-75" and
                         "top-interview-150" (studyPlanV2Detail query).
  striver_tuf.json       takeUforward's current Striver SDE sheet ("Striver's
                         180", 179 problems in 17 topics). It replaced the
                         older 191-problem list on the same page.
  lc_meta.json           title / LeetCode id / difficulty of every LeetCode
                         problem that is in a sheet but not in neetcode.json
                         (public `question(titleSlug:)` query, problem data
                         only).

Problems are keyed by LeetCode slug. Items of the Striver sheet that are not
on LeetCode (or that repeat a LeetCode problem already in the sheet) get the
key `tuf:<slug>` and a `url`; they can only be ticked by hand. Their
difficulty is hand-assigned (MANUAL_DIFFICULTY), as is nothing else.
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "tools" / "sheet_sources"
OUT = ROOT / "assets" / "dsa" / "sheets.json"

TUF_SHEET_PAGE = "https://takeuforward.org/interviews/strivers-sde-sheet-top-coding-interview-problems/"

# Rough difficulty of the Striver items that are not on LeetCode (judged by
# hand, since the source has none).
MANUAL_DIFFICULTY = {
    "count-inversions": "Hard",
    "count-subarrays-with-given-xor-k": "Medium",
    "find-nth-root-of-a-number": "Medium",
    "aggressive-cows": "Hard",
    "kth-element-of-2-sorted-arrays": "Hard",
    "length-of-loop-in-ll": "Medium",
    "sort-a-ll-of-0-s-1-s-and-2-s": "Medium",
    "n-meetings-in-one-room": "Easy",
    "job-sequencing-problem": "Medium",
    "heapify-algorithm": "Medium",
    "build-heap-from-a-given-array": "Medium",
    "implement-min-heap": "Medium",
    "top-view-of-bt": "Medium",
    "minimum-time-taken-to-burn-the-bt-from-a-given-node": "Medium",
    "print-root-to-leaf-path-in-bt": "Easy",
    "topological-sort-or-kahns-algorithm": "Medium",
    "kosaraju-s-algorithm": "Hard",
    "articulation-point-in-graph": "Hard",
    "shortest-path-in-undirected-graph-with-unit-weights": "Medium",
    "shortest-path-in-dag": "Medium",
    "dijkstra-s-algorithm": "Medium",
    "bellman-ford-algorithm": "Medium",
    "floyd-warshall-algorithm": "Medium",
    "disjoint-set": "Medium",
    "frog-jump-with-k-distances": "Easy",
    "ninja-s-training": "Medium",
    "0-and-1-knapsack": "Medium",
    "longest-common-substring": "Medium",
    "matrix-chain-multiplication": "Hard",
    "rabin-karp-algorithm": "Medium",
    "z-function": "Medium",
    "find-the-repeating-and-missing-number": "Medium",
    "print-all-primes-till-n": "Easy",
}

# takeUforward still links an old slug that LeetCode renamed.
RENAMED = {"implement-strstr": "find-the-index-of-the-first-occurrence-in-a-string"}

PROBLEM_URL = re.compile(r"^https://leetcode\.com/problems/([a-z0-9-]+)/?$")


def load(name):
    with open(SRC / name, encoding="utf-8") as f:
        return json.load(f)


def title_case_difficulty(d):
    return {"EASY": "Easy", "MEDIUM": "Medium", "HARD": "Hard"}.get(d.upper(), d)


def yt_id(url_or_id):
    """11-character YouTube id from a youtu.be / youtube.com link, or ''."""
    m = re.search(r"(?:youtu\.be/|v=)([A-Za-z0-9_-]{11})", url_or_id or "")
    if m:
        return m.group(1)
    return url_or_id if re.fullmatch(r"[A-Za-z0-9_-]{11}", url_or_id or "") else ""


def tuf_key(slug):
    return "tuf:" + re.sub(r"[^a-z0-9]+", "-", slug.lower()).strip("-")


class Catalog:
    def __init__(self):
        self.problems = {}

    def add(self, slug, **fields):
        """Adds or fills in a problem. Existing values are kept; empty ones are not stored."""
        p = self.problems.setdefault(slug, {})
        for k, v in fields.items():
            if v in (None, "", False):
                continue
            p.setdefault(k, v)


def main():
    cat = Catalog()
    nc = load("neetcode.json")
    meta = load("lc_meta.json")
    plans = load("lc_study_plans.json")
    grind = load("grind_questions.json")

    # LeetCode's own titles come first, then lc_meta, then the Grind list, then NeetCode's.
    for plan in plans.values():
        for g in plan["groups"]:
            for q in g["questions"]:
                cat.add(q["slug"], title=q["title"], difficulty=title_case_difficulty(q["difficulty"]))
    for slug, m in meta.items():
        cat.add(slug, title=m["title"], difficulty=m["difficulty"], lcId=m["lcId"], premium=m["premium"])
    for q in grind:
        cat.add(q["slug"], title=q["title"], difficulty=q["difficulty"], premium=q["premium"])
    for x in nc:
        slug = x["link"].strip("/")
        m = re.match(r"^(\d+)", x["code"])
        cat.add(
            slug,
            title=x["problem"],
            difficulty=x["difficulty"],
            lcId=int(m.group(1)) if m else None,
            pattern=x["pattern"],
            video=x.get("video"),
            premium=x.get("premium", False),
        )

    sheets = []

    # ---- NeetCode ----
    def by_pattern(flag):
        sections = {}
        for x in nc:
            if flag is None or x.get(flag):
                sections.setdefault(x["pattern"], []).append(x["link"].strip("/"))
        return [{"title": t, "problems": ps} for t, ps in sections.items()]

    sheets.append({
        "id": "neetcode150", "title": "NeetCode 150", "short": "NC 150",
        "source": "neetcode.io/practice", "sections": by_pattern("neetcode150"),
    })
    sheets.append({
        "id": "blind75", "title": "Blind 75", "short": "Blind 75",
        "source": "neetcode.io/practice (the Blind 75 filter)", "sections": by_pattern("blind75"),
    })
    sheets.append({
        "id": "neetcode-all", "title": "NeetCode All", "short": "NC All",
        "source": "neetcode.io/practice (all problems)", "sections": by_pattern(None),
    })

    # ---- Grind 75 ----
    sheets.append(grind_sheet(grind))

    # ---- LeetCode study plans ----
    for plan_id, sheet_id, title, short in [
        ("leetcode-75", "leetcode75", "LeetCode 75", "LC 75"),
        ("top-interview-150", "top-interview-150", "Top Interview 150", "Top 150"),
    ]:
        plan = plans[plan_id]
        sheets.append({
            "id": sheet_id, "title": title, "short": short,
            "source": f"leetcode.com/studyplan/{plan_id}",
            "sections": [{"title": g["name"], "problems": [q["slug"] for q in g["questions"]]} for g in plan["groups"]],
        })

    # ---- Striver ----
    sheets.append(striver_sheet(cat, load("striver_tuf.json")))

    # Every sheet slug must have a catalog entry.
    for s in sheets:
        for sec in s["sections"]:
            for slug in sec["problems"]:
                if slug not in cat.problems:
                    sys.exit(f"{s['id']}: {slug} has no catalog entry")
    # Drop catalog entries no sheet uses, and fail on entries without a difficulty.
    used = {slug for s in sheets for sec in s["sections"] for slug in sec["problems"]}
    cat.problems = {k: v for k, v in cat.problems.items() if k in used}
    for slug, p in cat.problems.items():
        if p.get("difficulty") not in ("Easy", "Medium", "Hard"):
            sys.exit(f"{slug}: no difficulty")

    write(cat.problems, sheets)
    for s in sheets:
        n = sum(len(sec["problems"]) for sec in s["sections"])
        print(f"{s['id']:18} {n:4}  ({len(s['sections'])} sections)")
    print(f"{len(cat.problems)} problems in total")


def grind_sheet(grind):
    """The page's default view: 8 weeks x 8 hours, all topics and difficulties.

    Questions are taken in priority order until the time budget (60 * hours *
    weeks minutes, each question costing 1.96 x its duration) runs out, then
    cut into weeks by the same budget per week.
    """
    weeks, hours = 8, 8
    ordered = sorted(grind, key=lambda q: q["priority"])  # stable, like the page
    budget = 60 * hours * weeks
    chosen = []
    for q in ordered:
        budget -= 1.96 * q["duration"]
        if budget < 0:
            break
        chosen.append(q)
    per_week = 60 * hours
    week, used, sections = 1, 0.0, {1: []}
    for q in chosen:
        cost = 1.96 * q["duration"]
        if week < weeks and used + cost > per_week:
            week += 1
            used = 0.0
            sections[week] = []
        sections[week].append(q["slug"])
        used += cost
    return {
        "id": "grind75", "title": "Grind 75", "short": "Grind 75",
        "source": "techinterviewhandbook.org/grind75 (default: 8 weeks, 8 hours a week)",
        "sections": [{"title": f"Week {w}", "problems": ps} for w, ps in sections.items()],
    }


def striver_sheet(cat, tree):
    seen_lc = set()
    sections = []

    def walk(node, out):
        if "label" not in node:
            for c in node["children"]:
                walk(c, out)
            return
        label, link = node["label"], node["leetcode"]
        blog = "https://takeuforward.org" + node["blog"] if node["blog"] else ""
        video = yt_id(node["video"])
        m = PROBLEM_URL.match(link)
        slug = RENAMED.get(m.group(1), m.group(1)) if m else None
        if slug and slug not in seen_lc:
            seen_lc.add(slug)
            cat.add(slug, video=video)
            out.append(slug)
            return
        # Not on LeetCode, or already in this sheet: ticked by hand.
        key = tuf_key(node["slug"])
        if slug:  # repeats a LeetCode problem
            difficulty = cat.problems[slug]["difficulty"]
            url = f"https://leetcode.com/problems/{slug}/"
        else:
            difficulty = MANUAL_DIFFICULTY.get(key[4:])
            url = blog or link or TUF_SHEET_PAGE
            if difficulty is None:
                sys.exit(f"{key}: add a difficulty to MANUAL_DIFFICULTY")
        cat.add(key, title=label, difficulty=difficulty, url=url, video=video)
        out.append(key)

    for top in tree:
        problems = []
        walk(top, problems)
        sections.append({"title": top["title"], "problems": problems})
    return {
        "id": "striver-sde", "title": "Striver SDE Sheet", "short": "Striver",
        "source": "takeuforward.org (Striver's SDE sheet, current 179-problem version)", "sections": sections,
    }


def write(problems, sheets):
    OUT.parent.mkdir(parents=True, exist_ok=True)

    def line(obj):
        return json.dumps(obj, ensure_ascii=False, separators=(",", ":"))

    order = ["title", "difficulty", "lcId", "pattern", "video", "url", "premium"]
    rows = []
    for slug in sorted(problems):
        p = problems[slug]
        rows.append(f"{json.dumps(slug)}:{line({k: p[k] for k in order if k in p})}")
    with open(OUT, "w", encoding="utf-8") as f:
        f.write('{"problems":{\n' + ",\n".join(rows) + '\n},\n"sheets":[\n')
        f.write(",\n".join(line(s) for s in sheets))
        f.write("\n]}\n")


if __name__ == "__main__":
    main()
