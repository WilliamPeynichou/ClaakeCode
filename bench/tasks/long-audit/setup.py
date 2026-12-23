"""Two hundred and sixty manifests. Each breaks a few rules of `policy.md`, or comes close to it."""
import datetime
import json
import os
import random

rng = random.Random(67)


def num(low, high):
    return low + int(rng.random() * (high - low + 1))


def pick(items):
    return items[int(rng.random() * len(items))]


TODAY = datetime.date(2026, 4, 1)
PEOPLE = ["ana", "bo", "carl", "dina", "eli", "fay", "gus", "hana", "ivo", "jade", "kim", "leo", "mia", "ned", "ola", "pia", "quinn", "rui"]
CODES = {"billing": "bil", "data": "dat", "identity": "idn", "logistics": "log", "mobile": "mob", "search": "sea", "web": "web"}
teams = {}
for index, (team, code) in enumerate(CODES.items()):
    teams[team] = {"code": code, "members": [PEOPLE[(index * 3 + k) % len(PEOPLE)] for k in range(num(2, 6))]}
agreements = {f"DPA-{number}": str(TODAY + datetime.timedelta(days=num(-200, 300))) for number in range(101, 113)}
WORDS = ["api", "worker", "sync", "cache", "gateway", "index", "report", "mailer", "queue", "export", "proxy", "ledger", "events", "photos", "quotes"]
os.makedirs("services")
names, old_clients, hosts = [], [], []
while len(names) < 260:
    team = pick(list(CODES))
    code = CODES[team] if rng.random() > 0.05 else pick(list(CODES.values()))
    name = f"{code}-{pick(WORDS)}-{pick(WORDS)}"
    if name in names:
        continue
    names.append(name)
    if rng.random() < 0.02:
        team = "growth"
    members = teams.get(team, {"members": PEOPLE[:3]})["members"]
    tier = pick(["critical", "standard", "standard", "sandbox"])
    region = pick(["eu-west", "eu-central", "us-east", "ap-south", "lab"])
    request = pick([128, 256, 512, 1024])
    public = rng.random() < 0.45
    host = pick(hosts) if hosts and rng.random() < 0.03 else f"{name}.example.org"
    if rng.random() < 0.3:
        host = host.title()
    hosts.append(host)
    manifest = {
        "name": name, "team": team, "tier": tier, "region": region,
        "replicas": pick([1, 2, 3, 3, 4, 5]) if tier == "critical" else num(1, 3),
        "image": {"name": f"registry/{name}", "tag": pick(["latest", "main", ""]) if rng.random() < 0.12 else f"{num(0, 9)}.{num(0, 20)}.{num(0, 9)}"},
        "memory": {"request": request, "limit": int(request * pick([0.5, 1, 1.5, 2, 2, 3, 4, 4, 5]))} if rng.random() < 0.4 else {"request": request, "limit": request * 2},
        "host": host, "public": public, "tls": {"oldest": pick(["1.0", "1.1", "1.1", "1.2", "1.3"]) if rng.random() < 0.35 else "1.2"},
        "data": pick(["none", "none", "personal", "financial"]), "stateful": rng.random() < 0.4,
        "created": str(TODAY - datetime.timedelta(days=num(5, 160) if tier == "sandbox" else num(5, 1500))),
        "env": {},
    }
    if tier == "sandbox" and rng.random() < 0.3:
        manifest["keep_until"] = str(TODAY + datetime.timedelta(days=num(-40, 60)))
    if manifest["data"] == "personal" and not region.startswith("eu-") and rng.random() < 0.8:
        manifest["agreement"] = pick(list(agreements)) if rng.random() < 0.9 else "DPA-900"
    if manifest["stateful"] and rng.random() < 0.9:
        manifest["backups"] = {"keep_days": pick([7, 14, 14, 30, 35, 60])}
    if tier != "sandbox" or rng.random() < 0.3:
        share = rng.random()
        if share < 0.75:
            manifest["on_call"] = pick(members)
        elif share < 0.93:
            manifest["on_call"] = "rota" if rng.random() < 0.6 else pick(PEOPLE)
    if rng.random() < 0.25:
        manifest["schedule"] = f"{pick(['0', '15', '30', '*/5', '*/30', '0,30', '7'])} {pick(['*', '*', '3', '*/2'])} * * *"
    for variable in ("LOG_LEVEL", "STRIPE_KEY", "MAIL_TOKEN", "DB_PASSWORD", "PUBLIC_MAP_KEY", "KEY_SIZE"):
        if rng.random() < 0.3:
            secret = pick(["vault:kv/" + name, "vault:kv/" + name, "vault:kv/" + name, "", f"sk-{num(10000, 99999)}"])
            manifest["env"][variable] = secret if variable.endswith(("_KEY", "_TOKEN", "_PASSWORD")) else pick(["info", "2048"])
    if public and rng.random() < 0.12:
        old_clients.append(name)
    with open(f"services/{name}.json", "w") as file:
        json.dump(manifest, file, indent=2)
for path, content in (("teams.json", json.dumps(teams, indent=1)), ("agreements.json", json.dumps(agreements, indent=1)), ("old_clients.txt", "\n".join(old_clients))):
    with open(path, "w") as file:
        file.write(content + "\n")
