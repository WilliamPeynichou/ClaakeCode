import ast
import glob
import json

functions, menu = {}, {}
for path in glob.glob("desk/*/*.py"):
    module = path[:-3].replace("/", ".")
    tree = ast.parse(open(path).read())
    names = {item.name for item in tree.body if isinstance(item, ast.FunctionDef)}
    aliases = {alias.asname: f"{item.module}.{alias.name}" for item in tree.body if isinstance(item, ast.ImportFrom) for alias in item.names if alias.asname}
    for item in tree.body:
        if not isinstance(item, ast.FunctionDef):
            continue
        calls = set()
        for node in ast.walk(item):
            if isinstance(node, ast.Name) and node.id in names:
                calls.add(f"{module}.{node.id}")
            if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name) and node.value.id in aliases:
                calls.add(f"{aliases[node.value.id]}.{node.attr}")
            if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Call) and node.value.args:
                calls.add(f"{node.value.args[0].value}.{node.attr}")
        functions[f"{module}.{item.name}"] = calls
        for mark in item.decorator_list:
            menu[mark.args[0].value] = f"{module}.{item.name}"
events = open("events.txt").read().split()
todo = [menu[entry] for entry in json.load(open("menu.json"))] + list(json.load(open("jobs.json")).values())
todo += [name for name in functions if name.rsplit(".", 1)[1] in {"on_" + event for event in events}]
for node in ast.walk(ast.parse(open("desk/main.py").read())):
    if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Call) and node.value.args:
        todo.append(f"{node.value.args[0].value}.{node.attr}")
used = set()
while todo:
    name = todo.pop()
    if name not in used:
        used.add(name)
        todo += functions[name]
open("unused.txt", "w").write("\n".join(sorted(set(functions) - used)) + "\n")
