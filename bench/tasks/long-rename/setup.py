"""Eighty modules that call `shop.core.users.load_user` in every way Python allows."""
import json
import os
import sys
import random

rng = random.Random(31)


def num(low, high):
    return low + int(rng.random() * (high - low + 1))


def pick(items):
    return items[int(rng.random() * len(items))]


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    folder = os.path.dirname(path)
    while folder:
        open(os.path.join(folder, "__init__.py"), "a").close()
        folder = os.path.dirname(folder)
    with open(path, "w") as file:
        file.write(text)


write("shop/core/users.py", '''"""The accounts of the shop."""


def load_user(user_id, cache=True):
    """The account, from the cache unless `cache` is false."""
    return {"id": user_id, "source": "cache" if cache else "database"}
''')
write("shop/legacy/users.py", '''"""The accounts of the former shop. Another table, another meaning."""


def load_user(user_id, cache=True):
    return {"legacy": user_id, "kept": bool(cache)}
''')
write("shop/core/tools.py", '''def apply(function, *args, **options):
    return function(*args, **options)
''')

CORE = [
    ("from shop.core.users import load_user\n", "load_user({n})"),
    ("from shop.core.users import load_user\n", "load_user({n}, False)"),
    ("from shop.core.users import load_user\n", "load_user(user_id={n}, cache=False)"),
    ("from shop.core.users import load_user as fetch\n", "fetch({n}, cache=True)"),
    ("from shop.core.users import load_user as fetch\n", "fetch({n}, cache=flag)"),
    ("from shop.core import users\n", "users.load_user({n}, cache=not flag)"),
    ("from shop.core import users as accounts\n", "accounts.load_user({n}, flag)"),
    ("import shop.core.users\n", "shop.core.users.load_user({n})"),
    ("import shop.core.users as people\n", "people.load_user(cache=False, user_id={n})"),
    ("from shop.core import tools, users\n", "tools.apply(users.load_user, {n}, cache=flag)"),
    ("from shop.core import tools\nfrom shop.core.users import load_user\n", "tools.apply(load_user, {n})"),
    ("from shop.core import users\n", 'getattr(users, "load_user")({n}, False)'),
]
OTHER = [
    ("from shop.legacy.users import load_user as old_user\n", "old_user({n}, cache=False)"),
    ("from shop.legacy import users as legacy\n", "legacy.load_user({n})"),
    ("import shop.legacy.users as former\n", "former.load_user(user_id={n}, cache=flag)"),
]
PLAIN = [("", '{{"label": "load_user {n}"}}'), ("", "sorted([{n}, 3, 1])"), ("", "sum(range({n}))")]
names = []
for area in ("billing", "catalog", "delivery", "marketing", "returns", "stock", "support", "taxes"):
    for number in range(10):
        imports, functions = set(), []
        if rng.random() < 0.2:
            chosen = [("from shop.legacy.users import load_user\n", "load_user({n}, cache=flag)"), pick(PLAIN)]
        else:
            chosen = [pick(CORE) for _ in range(num(1, 3))] + [pick(OTHER)] * (rng.random() < 0.35) + [pick(PLAIN)]
        for index, (line, call) in enumerate(chosen):
            imports.update(part + "\n" for part in line.splitlines())
            doc = pick(['', '    """Uses load_user, see the guide."""\n', "    # load_user may be slow here\n"])
            functions.append(f"\n\ndef step_{index}(flag):\n{doc}    return {call.format(n=num(1, 999))}\n")
        write(f"shop/{area}/part_{number}.py", "".join(sorted(imports)) + "".join(functions))
        names += [(f"shop.{area}.part_{number}", f"step_{index}") for index in range(len(functions))]
sys.path.insert(0, os.getcwd())
sys.dont_write_bytecode = True
expected = {f"{module}.{name}": [getattr(__import__(module, fromlist=[name]), name)(flag) for flag in (True, False)] for module, name in names}
write("tests/test_behaviour.py", '''import importlib
import json
import pathlib
import unittest


class Behaviour(unittest.TestCase):
    def test_every_step_answers_as_before(self):
        expected = json.loads(pathlib.Path(__file__).with_name("expected.json").read_text())
        for name, answers in expected.items():
            module, function = name.rsplit(".", 1)
            step = getattr(importlib.import_module(module), function)
            with self.subTest(name):
                self.assertEqual([step(True), step(False)], answers)
''')
with open("tests/expected.json", "w") as file:
    json.dump(expected, file, indent=0)
