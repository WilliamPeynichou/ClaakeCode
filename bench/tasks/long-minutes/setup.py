"""Ninety-six meeting minutes. The present state of each subject needs all of them."""
import os
import random

rng = random.Random(19)


def num(low, high):
    return low + int(rng.random() * (high - low + 1))


def pick(items):
    return items[int(rng.random() * len(items))]


SUBJECTS = {
    "venue of the summer party": ["the town hall", "the old mill", "the school yard", "the riverside park"],
    "annual membership fee": ["18 euros", "22 euros", "25 euros", "30 euros"],
    "day of the choir rehearsals": ["Monday", "Tuesday", "Wednesday", "Thursday"],
    "supplier of the T-shirts": ["Brodeco", "Atelier Nord", "Textimax", "Fil et Cie"],
    "opening time of the library": ["9 am", "10 am", "2 pm", "4 pm"],
    "colour of the new banners": ["dark green", "orange", "navy blue", "burgundy"],
    "keeper of the keys": ["Nora", "Paul", "Ines", "Malik"],
    "newsletter rhythm": ["every week", "every two weeks", "every month", "every quarter"],
    "van rental company": ["Rentalis", "Carloc", "Movigo", "Transvan"],
    "guest of the autumn talk": ["Dr. Lenoir", "Ms. Abadi", "Mr. Costa", "Prof. Weiss"],
    "language of the welcome booklet": ["French", "French and English", "French and Arabic", "French and Spanish"],
    "place of the compost bins": ["behind the gym", "near the car park", "by the greenhouse", "at the north gate"],
    "deadline for the grant file": ["15 April", "30 April", "12 May", "2 June"],
    "price of the raffle ticket": ["1 euro", "2 euros", "3 euros", "5 euros"],
    "menu of the volunteers dinner": ["couscous", "lasagna", "paella", "raclette"],
    "software for the accounts": ["Paheko", "a spreadsheet", "AssoConnect", "Dolibarr"],
    "size of the first aid team": ["four people", "six people", "eight people", "ten people"],
    "route of the lantern walk": ["the canal path", "the ramparts", "the forest road", "the market square"],
    "music for the opening": ["a brass band", "a string quartet", "a DJ", "the choir"],
    "storage of the tents": ["the cellar", "Paul's barn", "the container", "the attic"],
}
PEOPLE = ["Nora", "Paul", "Ines", "Malik", "Chloe", "Yann", "Fatou", "Hugo"]
NOISE = [
    "{p} thanked the team that repaired the fence.", "The heating of the small room still makes noise; {p} will call the plumber.",
    "{p} reminded everyone to rinse the cups.", "Eleven people came to the first aid course.", "The minutes of the last meeting were read by {p}.",
    "A parent asked for more parking places; the town will answer.", "{p} counted {n} chairs in good condition and {m} to throw away.",
    "The bank statement was passed around: nothing unusual.", "{p} is looking for photos of last year.",
    "Two newcomers presented themselves and offered to help on Saturdays.", "The printer needs toner. {p} takes care of it.",
    "{p} showed the drawings made by the children; everybody liked them.", "It rained during the clean-up, but {n} bags were filled.",
    "The insurance letter arrived; {p} files it.", "{p} apologised for being late: the bridge was closed.",
]
SET = ["After a vote, the {s} will be {v}.", "Agreed by all: {v} for the {s}.", "For the {s}, we settle on {v}.", "{p} announced the outcome of the vote on the {s}: {v}."]
CHANGE = ["The {s} changes: it is now {v}.", "We go back on the {s}. {v2} it is, from today.", "Following complaints, the {s} moves to {v}.", "{p} asked to review the {s}; the group chose {v} this time."]
IDEA = ["{p} would like {v} for the {s}. Nobody followed.", "For the {s}, {p} mentioned {v}; we will see another year.", "Long talk about the {s}: {v} came up often, but nothing was decided."]
UNDO = ["The last change to the {s} is dropped: we return to what we had just before.", "{p} admitted that the latest choice for the {s} was a mistake. The one before it applies again."]
IF = ["If the town agrees, the {s} becomes {v}. Until then nothing moves."]
YES = ["The town agreed to our request about the {s}: what we had planned in that case applies."]
NO = ["The town refused our request about the {s}, so nothing changes there."]

meetings = [[] for _ in range(96)]
for subject, values in SUBJECTS.items():
    def say(week, lines, value=""):
        line = pick(lines).format(s=subject, v=value, v2=value[:1].upper() + value[1:], p=pick(PEOPLE))
        meetings[week].append(line[0].upper() + line[1:])

    weeks = []
    while len(weeks) < 11:
        week = num(0, 95)
        if week not in weeks:
            weeks.append(week)
    weeks.sort()
    past = [pick(values)]
    say(weeks[0], SET, past[-1])
    step = 1
    while step < 10:
        share = rng.random()
        others = [value for value in values if value != past[-1]]
        value = pick(others)
        if share < 0.32:
            say(weeks[step], CHANGE, value)
            past.append(value)
        elif share < 0.55:
            say(weeks[step], IDEA, value)
        elif share < 0.72 and len(past) > 1:
            say(weeks[step], UNDO)
            past.pop()
        else:
            say(weeks[step], IF, value)
            step += 1
            if rng.random() < 0.5:
                say(weeks[step], YES)
                past.append(value)
            else:
                say(weeks[step], NO)
        step += 1
    say(weeks[10], IDEA, pick([value for value in values if value != past[-1]]))
os.makedirs("minutes")
for week, lines in enumerate(meetings):
    lines += [pick(NOISE).format(p=pick(PEOPLE), n=num(12, 90), m=num(2, 11)) for _ in range(num(11, 17))]
    order = sorted(range(len(lines)), key=lambda _: rng.random())
    day, month = week * 7 % 28 + 1, week // 4
    with open(f"minutes/{week + 1:03d}.md", "w") as file:
        file.write(f"# Meeting {week + 1}, week {week % 52 + 1} of {2024 + week // 52}\n\nPresent: {', '.join(sorted(set(pick(PEOPLE) for _ in range(7))))}.\n\n")
        file.write("\n\n".join(" ".join(lines[i] for i in order[start:start + 4]) for start in range(0, len(order), 4)) + "\n")
