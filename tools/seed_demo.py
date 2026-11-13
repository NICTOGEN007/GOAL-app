"""Writes a sample state.json so the UI can be previewed with realistic data.
Usage: python3 tools/seed_demo.py <data dir>"""
import json, sys, os

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
rm = json.load(open(os.path.join(os.path.dirname(__file__), "..", "assets", "roadmap.json")))
weeks = [w for m in rm["months"] for w in m["weeks"]]

def keys(w):
    return [f"w{w['n']}.g{gi}.i{ii}" for gi, g in enumerate(w["groups"]) for ii in range(len(g["items"]))]

topics = {}
for w in weeks[:2]:
    for k in keys(w):
        topics[k] = "2026-11-01"
for k in keys(weeks[2])[:6]:
    topics[k] = "2026-11-10"
# one topic of week 2 left open so the "behind" state shows
topics.pop("w2.g2.i2")

state = {
    "version": 1,
    "roadmap_id": rm["id"],
    "start": "2026-10-26",
    "topics": topics,
    "builds": {"1": "2026-10-31", "2": "2026-11-07"},
    "ships": {
        "1": {"url": "https://github.com/demo/api-to-sqlite", "date": "2026-11-01"},
        "2": {"url": "https://github.com/demo/fastapi-rebuild", "date": "2026-11-08"},
    },
    "notes": {"3": "Structured output with Pydantic finally clicked. Revisit streaming."},
    "stages": {"p1": [True, True, False, False, False]},
    "outreach": [
        {"id": 1, "name": "Ravi (senior, runs a print shop)", "channel": "Warm intro", "note": "Wants an invoice bot demo", "status": 2, "date": "2026-11-05"},
        {"id": 2, "name": "Acme Dental", "channel": "Email", "note": "", "status": 0, "date": "2026-11-09"},
        {"id": 3, "name": "Priya, agency founder", "channel": "LinkedIn", "note": "Follow up Friday", "status": 1, "date": "2026-11-11"},
    ],
    "next_outreach_id": 4,
    "time": [
        {"date": "2026-11-09", "minutes": 120},
        {"date": "2026-11-10", "minutes": 105},
        {"date": "2026-11-11", "minutes": 60},
        {"date": "2026-11-12", "minutes": 45},
        {"date": "2026-11-02", "minutes": 700},
        {"date": "2026-10-28", "minutes": 820},
    ],
    "checks": [],
    "explain": {"m0.e0": 2, "m0.e1": 1},
    "profiles": [0],
    "settings": {"reminders": True, "hour": 19, "minute": 0, "github_user": "demo"},
}
json.dump(state, open(os.path.join(out, "state.json"), "w"))
print("seeded", out)
