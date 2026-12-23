"""A hundred and ten modules whose functions call each other, some of them from nowhere."""
import json
import os
import random

rng = random.Random(53)


def num(low, high):
    return low + int(rng.random() * (high - low + 1))


def pick(items):
    return items[int(rng.random() * len(items))]


VERBS = ["build", "check", "clean", "count", "draw", "find", "format", "group", "load", "merge", "parse", "save", "sort", "split", "sum"]
NOUNS = ["account", "badge", "basket", "card", "client", "draft", "entry", "folder", "invoice", "label", "letter", "note", "order", "page", "quote", "report", "stamp", "ticket"]
EVENTS = ["open", "close", "print", "archive", "assign", "remind", "export", "import"]
modules = [f"desk.{area}.{noun}s" for area in ("billing", "inbox", "people", "planning", "print", "search", "stats") for noun in NOUNS][:110]
functions = {}
for module in modules:
    noun = module.rsplit(".", 1)[1][:-1]
    names = []
    while len(names) < num(6, 9):
        name = f"{pick(VERBS)}_{noun}"
        if name not in names:
            names.append(name)
    for name in names:
        functions[f"{module}.{name}"] = {"calls": [], "event": None, "menu": None}
everything = list(functions)
order = {name: index for index, name in enumerate(sorted(everything, key=lambda _: rng.random()))}
for name in everything:
    for _ in range(num(1, 6)):
        other = pick(everything)
        # Never a circle, so that nothing keeps itself alive.
        if order[other] > order[name] and other not in functions[name]["calls"]:
            functions[name]["calls"].append(other)
live_events, live_menu = EVENTS[:5], []
for module in modules:
    if rng.random() < 0.3:
        event = pick(EVENTS)
        functions[f"{module}.on_{event}"] = {"calls": [pick(everything)], "event": event, "menu": None}
for index in range(60):
    name = pick(everything)
    if not functions[name]["menu"]:
        functions[name]["menu"] = f"{pick(['File', 'Tools', 'View'])}/{index:02d} {name.rsplit('.', 1)[1].replace('_', ' ')}"
        if rng.random() < 0.5:
            live_menu.append(functions[name]["menu"])
jobs = [pick(everything) for _ in range(25)]
main = [pick(everything) for _ in range(40)]


def source(module):
    own = [name for name in functions if name.rsplit(".", 1)[0] == module]
    imports, bodies = set(), []
    for name in own:
        calls = []
        for other in functions[name]["calls"]:
            home, short = other.rsplit(".", 1)
            package, last = home.rsplit(".", 1)
            style = int(rng.random() * 4)
            if home == module:
                calls.append(f"{short}(value)")
            elif style == 0:
                imports.add(f"from {package} import {last} as {package.rsplit('.', 1)[1]}_{last}")
                calls.append(f"{package.rsplit('.', 1)[1]}_{last}.{short}(value)")
            elif style == 1:
                calls.append(f"import_module(\"{home}\").{short}(value)")
                imports.add("from importlib import import_module")
            elif style == 2:
                alias = f"{package.rsplit('.', 1)[1]}_{short}"
                calls.append(f"(__import__(\"{home}\", fromlist=[\"{short}\"]).{short})(value)")
            else:
                calls.append(f"{package.rsplit('.', 1)[1]}_{last}.{short}(value)")
                imports.add(f"from {package} import {last} as {package.rsplit('.', 1)[1]}_{last}")
        mark = ""
        if functions[name]["menu"]:
            imports.add("from desk.menu import register")
            mark = f"@register(\"{functions[name]['menu']}\")\n"
        doc = f"    # See also {pick(everything)}.\n" if rng.random() < 0.3 else ""
        bodies.append(f"{mark}def {name.rsplit('.', 1)[1]}(value):\n{doc}    return [value{''.join(', ' + call for call in calls)}]\n")
    return "\n".join(sorted(imports)) + "\n\n\n" + "\n\n".join(bodies)


def write(path, text):
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    with open(path, "w") as file:
        file.write(text)


for module in modules:
    write(module.replace(".", "/") + ".py", source(module))
    write(module.replace(".", "/").rsplit("/", 1)[0] + "/__init__.py", "")
write("desk/__init__.py", "")
write("desk/menu.py", '''import json

ENTRIES = {}


def register(entry):
    def keep(function):
        ENTRIES[entry] = function
        return function
    return keep


def choose(entry, value):
    if entry in json.load(open("menu.json")):
        return ENTRIES[entry](value)
''')
write("desk/hooks.py", '''import importlib
import pkgutil

import desk


def fire(event, value):
    if event not in open("events.txt").read().split():
        return
    for found in pkgutil.walk_packages(desk.__path__, "desk."):
        hook = getattr(importlib.import_module(found.name), "on_" + event, None)
        if hook:
            hook(value)
''')
write("desk/main.py", "from importlib import import_module\n\nfrom desk import hooks, menu\n\n\ndef main(value):\n"
      + "".join(f"    import_module(\"{name.rsplit('.', 1)[0]}\").{name.rsplit('.', 1)[1]}(value)\n" for name in main) + "\n\nif __name__ == \"__main__\":\n    main(1)\n")
write("jobs.json", json.dumps({f"job-{index}": name for index, name in enumerate(jobs)}, indent=1))
write("events.txt", "\n".join(live_events) + "\n")
write("menu.json", json.dumps(sorted(live_menu), indent=1))
