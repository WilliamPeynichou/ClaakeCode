import re

rules = {}
zones = {int(zone): names.split(", ") for zone, names in re.findall(r"- Zone (\d): (.+)\.", open("rules/01-zones.md").read())}
table = re.findall(r"\| ([\d.]+) kg \| (.+) \|", open("rules/03-base-prices.md").read())
base = [(float(limit), [float(price) for price in prices.split(" | ")]) for limit, prices in table]
fuel = [float(rate) for rate in re.findall(r": ([\d.]+) %", open("rules/05-fuel.md").read())]
october = float(re.search(r"it is ([\d.]+) %", open("rules/14-amendment-september.md").read())[1])
remote = {country: starts.split(", ") for country, starts in re.findall(r"- (.+): (.+)", open("rules/07-remote.md").read())}
open("tariff.py", "w").write(f'''import datetime
import math
from decimal import ROUND_HALF_UP, Decimal

ZONES = {zones}
BASE = {base}
FUEL = {fuel}
OCTOBER = {october}
REMOTE = {remote}


def price(parcel):
    day = parcel["date"]
    march, june, september = day >= "2026-03-01", day >= "2026-06-15", day >= "2026-09-01"
    country, service, level = parcel["country"], parcel["service"], parcel["level"]
    zone = next((zone for zone, names in ZONES.items() if country in names), None)
    if country == "Switzerland" and march:
        zone = 3
    sides = [parcel["length"], parcel["width"], parcel["height"]]
    long = max(sides) > 120
    if zone is None or parcel["weight"] > 30 or max(sides) > 200 or (long and service == "express" and not september):
        return None
    charged = max(parcel["weight"], sides[0] * sides[1] * sides[2] / (4000 if service == "express" else 5000))
    total = next((prices[zone - 1] for limit, prices in BASE if charged <= limit), None)
    if total is None:
        total = BASE[-1][1][zone - 1] + 0.95 * math.ceil(charged - 30)
    if service == "eco" and zone <= 3:
        total *= 0.92
    if service == "express":
        total *= 1.8 if june and zone != 6 else 1.9
    discount = {{"none": 0, "bronze": 0.03, "silver": 0.05 if june and charged > 20 else 0.07, "gold": 0.12}}[level]
    total *= 1 - discount
    month = int(day[5:7])
    total *= 1 + (OCTOBER if month == 10 else FUEL[month - 1]) / 100
    if long:
        total += 18.5
    starts = REMOTE.get(country, [])
    if country == "Hungary" and june:
        starts = [str(start) for start in range(21, 30)]
    if any(parcel["postcode"].startswith(start) for start in starts):
        total += 9.8
    if parcel["value"] > 100:
        cover = max(2, parcel["value"] * 0.008)
        total += cover / 2 if level == "gold" else cover
    if datetime.date.fromisoformat(day).weekday() >= 5 and level != "gold":
        total += 6.9
    total = max(total, 7 if march and not september else 6.5)
    return float(Decimal(str(round(total, 6))).quantize(Decimal("0.01"), ROUND_HALF_UP))
''')
