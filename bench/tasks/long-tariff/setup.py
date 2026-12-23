"""The tariff, spread over fourteen documents, and four worked examples."""
import json
import os
import random

rng = random.Random(23)


def num(low, high):
    return low + int(rng.random() * (high - low + 1))


def pick(items):
    return items[int(rng.random() * len(items))]


ZONES = {
    1: ["France", "Monaco", "Andorra"],
    2: ["Belgium", "Germany", "Luxembourg", "Netherlands", "Spain", "Italy", "Portugal", "Switzerland"],
    3: ["Austria", "Denmark", "Ireland", "Poland", "Czechia", "Sweden", "Hungary", "Slovenia", "United Kingdom"],
    4: ["Finland", "Greece", "Norway", "Romania", "Bulgaria", "Croatia", "Estonia", "Latvia", "Lithuania", "Malta", "Cyprus"],
    5: ["Canada", "United States", "Morocco", "Tunisia", "Algeria", "Senegal", "Turkey", "Israel"],
    6: ["Australia", "Brazil", "Japan", "India", "South Africa", "Vietnam", "Mexico", "Chile", "New Zealand"],
}
BRACKETS = [0.5, 1, 2, 5, 10, 15, 20, 30]
FUEL = {month: round(4 + 0.25 * num(0, 36), 2) for month in range(1, 13)}
REMOTE = {"France": ["20", "05"], "Spain": ["35", "38", "07"], "Italy": ["07", "98"], "Norway": ["99"], "United Kingdom": ["HS", "ZE", "KW"],
          "Portugal": ["9"], "Greece": ["84", "85"], "Canada": ["X0", "Y1"], "Australia": ["08"]}
base = {zone: [round(4.2 + 2.1 * zone + 0.05 * num(0, 9), 2)] for zone in ZONES}
for zone, prices in base.items():
    for bracket in BRACKETS[1:]:
        prices.append(round(prices[-1] + zone * 0.9 + bracket * 0.35 + 0.05 * num(0, 9), 2))
data = {"zones": ZONES, "base": base, "fuel": FUEL}
MONTHS = "January February March April May June July August September October November December".split()


def chat(count):
    lines = [
        "Our drivers wear a badge and never ask for money.", "A parcel that is not collected goes back to its sender after fifteen days.",
        "Labels must lie flat, away from the edges.", "The customer service answers from Monday to Friday.",
        "Pictures of the parcel help when something is broken.", "We thank the partners who took part in the survey.",
        "Every depot recycles its cardboard.", "The tracking number is printed twice.", "Do not cover the bar code with tape.",
        "This page replaces the leaflet of last year.", "Keep the receipt until the parcel has arrived.",
    ]
    return " ".join(pick(lines) for _ in range(count))


pages = {
    "01-zones.md": "# Zones\n\nThe zone depends on the country of delivery.\n\n" + "\n".join(f"- Zone {zone}: {', '.join(names)}." for zone, names in ZONES.items())
    + "\n\nA country that is not listed is not served: the parcel is refused.\n\n" + chat(9),
    "02-weight.md": "# Weight\n\nThe price follows the charged weight: the larger of the real weight and the volume weight. "
    "The volume weight is length x width x height, in centimetres, divided by 5000. For the express service, it is divided by 4000.\n\n"
    "The charged weight is not rounded. A parcel whose real weight is over 30 kg is refused. When only the volume weight goes over 30 kg, "
    "the price of 30 kg applies, plus 0.95 euro for each kilogram begun above 30.\n\n" + chat(9),
    "03-base-prices.md": "# Base prices\n\nEuros, for a charged weight up to the given limit, limit included.\n\n| up to | " + " | ".join(f"zone {zone}" for zone in ZONES) + " |\n|" + "---|" * 7 + "\n"
    + "\n".join(f"| {bracket} kg | " + " | ".join(f"{base[zone][i]:.2f}" for zone in ZONES) + " |" for i, bracket in enumerate(BRACKETS)) + "\n\n" + chat(6),
    "04-services.md": "# Services\n\nThree services exist. `eco`: the base price less 8 %, for zones 1 to 3 only; anywhere else it is charged like `standard`. "
    "`standard`: the base price. `express`: the base price times 1.9.\n\nThe service changes the base price only, extra kilograms included, never the surcharges.\n\n" + chat(10),
    "05-fuel.md": "# Fuel\n\nA percentage of the base price after the service, for the month of shipping.\n\n" + "\n".join(f"- {MONTHS[m - 1]}: {rate:.2f} %" for m, rate in FUEL.items()) + "\n\n" + chat(6),
    "06-size.md": "# Size\n\nWhen the longest side is over 120 cm, add 18.50 euros. Over 200 cm the parcel is refused. A parcel that pays this "
    "surcharge cannot travel as `express`: it is refused too.\n\n" + chat(8),
    "07-remote.md": "# Remote areas\n\nAdd 9.80 euros when the postcode starts with one of these signs.\n\n" + "\n".join(f"- {country}: {', '.join(starts)}" for country, starts in REMOTE.items()) + "\n\n" + chat(7),
    "08-customers.md": "# Customers\n\nThe customer has a level: `none`, `bronze`, `silver` or `gold`. Bronze takes 3 % off, silver 7 %, gold 12 %. The discount applies to the "
    "base price after the service, before the fuel is worked out: the fuel is therefore a percentage of the discounted price. It does not touch the other surcharges.\n\n" + chat(8),
    "09-value.md": "# Declared value\n\nUp to 100 euros of declared value, cover is free. Above, it costs 0.8 % of the whole declared value, with a minimum of 2 euros. "
    "Gold customers pay half of that cost; the minimum applies before the half.\n\n" + chat(8),
    "10-weekend.md": "# Weekend\n\nA pickup on a Saturday or a Sunday costs 6.90 euros. Gold customers do not pay it.\n\n" + chat(9),
    "11-total.md": "# Total\n\nAdd everything, then round to the cent, halves up. The total is never under 6.50 euros.\n\n" + chat(9),
    "12-amendment-march.md": "# Amendment of 1 March 2026\n\nFrom this day on: Switzerland is in zone 3. The minimum total is 7 euros.\n\n" + chat(5),
    "13-amendment-june.md": "# Amendment of 15 June 2026\n\nFrom this day on: `express` is the base price times 1.8, except for zone 6 which stays at 1.9. "
    "The discount of silver customers falls to 5 % for a charged weight over 20 kg. Hungary is served from another depot: 21 to 29 are remote starts for it.\n\n" + chat(5),
    "14-amendment-september.md": "# Amendment of 1 September 2026\n\nThe change of minimum decided in March ends today: the first minimum applies again. "
    f"The fuel of October was printed wrong: it is {FUEL[10] + 1.5:.2f} %. The rule that refuses `express` for long parcels is lifted from today; they pay the surcharge like the others.\n\n" + chat(5),
}
os.makedirs("rules")
for name, page in pages.items():
    with open(f"rules/{name}", "w") as file:
        file.write(page + "\n")
examples = [
    [{"date": "2026-02-10", "country": "France", "postcode": "69003", "weight": 1.4, "length": 30, "width": 20, "height": 10, "service": "standard", "level": "none", "value": 40}, None],
    [{"date": "2026-02-14", "country": "Spain", "postcode": "35010", "weight": 3, "length": 40, "width": 40, "height": 30, "service": "eco", "level": "bronze", "value": 180}, None],
    [{"date": "2026-04-02", "country": "Peru", "postcode": "15001", "weight": 1, "length": 20, "width": 20, "height": 20, "service": "standard", "level": "gold", "value": 0}, None],
]
for case in examples[:2]:
    parcel = case[0]
    zone = 1 if parcel["country"] == "France" else 2
    charged = max(parcel["weight"], parcel["length"] * parcel["width"] * parcel["height"] / 5000)
    price = base[zone][next(i for i, bracket in enumerate(BRACKETS) if charged <= bracket)]
    price *= 0.92 * 0.97 if zone == 2 else 1
    price *= 1 + FUEL[2] / 100
    case[1] = round(price + (9.8 + 2 + 6.9 if zone == 2 else 0) + 1e-9, 2)
with open("examples.json", "w") as file:
    json.dump([{"parcel": parcel, "price": price} for parcel, price in examples], file, indent=1)
