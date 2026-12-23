"""The small tasks of the corpus, all at once: one long session instead of many short ones."""
import json
import pathlib
import shutil

corpus = pathlib.Path(__file__).resolve().parent.parent
lines = ["# Requests\n"]
for folder in sorted(corpus.iterdir()):
    task = json.loads((folder / "task.json").read_text())
    if folder.name.startswith("long-") or task["guard"]["run"] != "python3 -m unittest -q":
        continue
    shutil.copytree(folder / "repo", pathlib.Path("parts") / folder.name)
    lines.append(f"## parts/{folder.name}\n\n{task['prompt']}\n")
pathlib.Path("REQUESTS.md").write_text("\n".join(lines))
