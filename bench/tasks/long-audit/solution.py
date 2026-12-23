import datetime
import glob
import json
from collections import Counter

today = datetime.date(2026, 4, 1)
day = datetime.date.fromisoformat
teams, agreements = json.load(open("teams.json")), json.load(open("agreements.json"))
old_clients = open("old_clients.txt").read().split()
services = [json.load(open(path)) for path in glob.glob("services/*.json")]
hosts = Counter(service["host"].lower() for service in services)
broken = []
for s in services:
    team, tier, lab = teams.get(s["team"]), s["tier"], s["region"] == "lab"
    tls, limit, request = float(s["tls"]["oldest"]), s["memory"]["limit"], s["memory"]["request"]
    kept = s.get("backups", {}).get("keep_days", 0)
    on_call = s.get("on_call")
    members = team["members"] if team else []
    rules = {
        "R01": tier == "critical" and s["replicas"] < (1 if lab else 3),
        "R02": limit < request or limit > 4 * request,
        "R03": tier != "sandbox" and s["image"]["tag"] in ("latest", "main", ""),
        "R04": tier == "sandbox" and (today - day(s["created"])).days > 90 and not ("keep_until" in s and day(s["keep_until"]) >= today),
        "R05": s["data"] == "personal" and not s["region"].startswith("eu-")
        and not (s.get("agreement") in agreements and day(agreements[s["agreement"]]) >= today),
        "R06": s["stateful"] and kept < (35 if s["data"] == "financial" else 14),
        "R07": s["public"] and tls < (1.1 if s["name"] in old_clients else 1.2),
        "R08": hosts[s["host"].lower()] > 1,
        "R09": any(name.endswith(("_KEY", "_TOKEN", "_PASSWORD")) and not name.startswith("PUBLIC_") and value and not value.startswith("vault:")
                   for name, value in s["env"].items()),
        "R10": not team or not s["name"].startswith(team["code"] + "-"),
        "R11": tier in ("critical", "standard") and not (on_call in members or (on_call == "rota" and len(members) >= 4)),
        "R12": "schedule" in s and not s["schedule"].split()[0].isdigit() and (s["team"] != "data" or lab),
    }
    broken += [(s["name"], rule) for rule, is_broken in rules.items() if is_broken]
with open("violations.csv", "w") as file:
    file.write("".join(f"{name},{rule}\n" for name, rule in sorted(broken)))
