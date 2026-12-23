"""One day of logs. A release of the payments refuses the orders in Swiss francs until it is taken back."""
import json
import os
import random

rng = random.Random(41)


def num(low, high):
    return low + int(rng.random() * (high - low + 1))


def pick(items):
    return items[int(rng.random() * len(items))]


def trace():
    return "".join(pick("0123456789abcdef") for _ in range(16))


def clock(second):
    return f"2026-03-12T{second // 3600:02d}:{second % 3600 // 60:02d}:{second % 60:02d}.{num(0, 999):03d}Z"


logs = {name: [] for name in ("gateway", "auth", "cart", "payments", "inventory", "mailer")}


def text(service, second, level, line):
    logs[service].append((second, len(logs[service]), f"{clock(second)} {level} {service} {line}"))


def payment(second, **fields):
    logs["payments"].append((second, len(logs["payments"]), json.dumps({"ts": clock(second), **fields})))


START, END = 14 * 3600 + 451, 15 * 3600 + 22 * 60 + 8


def order(second, user, currency, retry_of=None, tries=0):
    own = trace()
    again = f" retry_of={retry_of}" if retry_of else ""
    text("auth", second, "INFO", f"trace={own} session ok user={user}")
    text("cart", second, "INFO", f"trace={own} cart locked items={num(1, 9)}")
    status = 201
    if currency == "CHF" and START <= second < END:
        payment(second, level="error", trace=own, msg="charge refused", reason="minor unit missing", currency=currency)
        status = 502
    elif rng.random() < 0.02:
        payment(second, level="warn", trace=own, msg="charge refused", reason="card declined", currency=currency)
        status = 402
    elif rng.random() < 0.004:
        payment(second, level="error", trace=own, msg="charge refused", reason="bank timeout", currency=currency)
        status = 502
    else:
        payment(second, level="info", trace=own, msg="charge accepted", currency=currency, minor=num(300, 90000))
    if status == 201 and 67200 <= second < 67900 and rng.random() < 0.3:
        text("inventory", second, "ERROR", f"trace={own} reservation timeout after 5000ms")
        status = 504
    else:
        text("inventory", second, "INFO", f"trace={own} reserved warehouse={pick('ABCD')}")
    text("gateway", second, "INFO" if status == 201 else "ERROR", f"trace={own} user={user} POST /orders {status} {num(40, 900)}ms{again}")
    if status == 201:
        text("mailer", second + 2, "INFO", f"trace={own} confirmation queued")
    elif status == 502 and tries < 3 and rng.random() < 0.7:
        order(second + num(20, 1500), user, currency, own, tries + 1)


for second, service, version in [
    (21700, "gateway", "gateway@2.40.0"), (33120, "payments", "payments@4.18.1"), (50580, "cart", "cart@9.3.0"),
    (START, "payments", "payments@4.18.2"), (51300, "mailer", "mailer@1.9.4"), (END, "payments", "payments@4.18.1"),
    (66000, "inventory", "inventory@7.0.0"),
]:
    if service == "payments":
        payment(second, level="info", msg="release started", version=version)
    else:
        text(service, second, "INFO", f"release started version={version}")
for second in (30010, 41200, 49000):
    payment(second, level="warn", trace=trace(), msg="charge refused", reason="minor unit missing", currency="XTS", test=True)
for _ in range(7600):
    share = rng.random()
    currency = "EUR" if share < 0.68 else "USD" if share < 0.84 else "GBP" if share < 0.92 else "CHF"
    order(num(6 * 3600, 22 * 3600), f"u-{num(1, 2600)}", currency)
os.makedirs("logs")
for name, lines in logs.items():
    with open(f"logs/{name}.log", "w") as file:
        file.writelines(line + "\n" for _, _, line in sorted(lines))
