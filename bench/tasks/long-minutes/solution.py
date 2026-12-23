import glob
import json
import re

past, waiting = {}, {}
low = lambda text: text[0].lower() + text[1:]
values = {"After a vote, the (.+?) will be (.+)": 0, "Agreed by all: (.+) for the (.+)": 1, "For the (.+?), we settle on (.+)": 0,
          "\\w+ announced the outcome of the vote on the (.+?): (.+)": 0, "The (.+?) changes: it is now (.+)": 0,
          "We go back on the (.+?)\\. (.+) it is, from today": 0, "Following complaints, the (.+?) moves to (.+)": 0,
          "\\w+ asked to review the (.+?); the group chose (.+) this time": 0}
known = {}
for name in sorted(glob.glob("minutes/*.md")):
    body = " ".join(open(name).read().split("\n\n", 2)[2].split())
    # "Dr." and the like do not end a sentence.
    body = re.sub(r"\b(Dr|Ms|Mr|Prof)\. ", r"\1# ", body)
    body = re.sub(r"(We go back on the [^.]+)\. ", r"\1@ ", body)
    for line in re.split(r"(?<=\.) ", body):
        line = line.rstrip(".").replace("#", ".").replace("@", ".")
        for pattern, swapped in values.items():
            found = re.fullmatch(pattern, line)
            if found:
                subject, value = (found[2], found[1]) if swapped else (found[1], found[2])
                past.setdefault(subject, []).append(value)
        found = re.fullmatch("The last change to the (.+?) is dropped: .+", line) or re.fullmatch(r"\w+ admitted that the latest choice for the (.+?) was a mistake", line)
        if found:
            past[found[1]].pop()
        found = re.fullmatch("If the town agrees, the (.+?) becomes (.+)", line)
        if found:
            waiting[found[1]] = found[2]
        found = re.fullmatch("The town agreed to our request about the (.+?): .+", line)
        if found:
            past[found[1]].append(waiting[found[1]])
answer = {subject: choices[-1] for subject, choices in past.items()}
json.dump(answer, open("decisions.json", "w"), indent=1)
