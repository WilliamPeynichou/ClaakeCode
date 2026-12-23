import json
import re

refused, release, version = [], None, None
for line in open("logs/payments.log"):
    entry = json.loads(line)
    if "version" in entry:
        release = entry["version"]
    if entry.get("reason") == "minor unit missing" and not entry.get("test"):
        refused.append(entry["trace"])
        version = version or release
requests = {}
for line in open("logs/gateway.log"):
    found = re.search(r"trace=(\w+) user=(\S+) POST /orders (\d+) \d+ms(?: retry_of=(\w+))?", line)
    if found:
        requests[found[1]] = found.groups()[1:]


def first(trace):
    while requests[trace][2]:
        trace = requests[trace][2]
    return trace


taken = {first(trace) for trace, (_, status, _) in requests.items() if status == "201"}
hit = {first(trace) for trace in refused}
answer = {
    "release": version,
    "first_trace": refused[0],
    "affected_users": len({requests[trace][0] for trace in refused}),
    "lost_orders": len(hit - taken),
}
json.dump(answer, open("answer.json", "w"))
