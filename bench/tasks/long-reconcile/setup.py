"""Invoices and bank lines that should agree, with a few planted differences."""
import csv
import random

rng = random.Random(77)


def num(low, high):
    return low + int(rng.random() * (high - low + 1))


def pick(items):
    return items[int(rng.random() * len(items))]


def money(cents):
    whole, rest = divmod(cents, 100)
    grouped = f"{whole:,}".replace(",", pick([" ", ".", ""]))
    return f"{grouped},{rest:02d}"


def bank_date(day, month):
    return pick([f"{day:02d}/{month:02d}/2025", f"{day:02d}/{month:02d}/25"])


def label(client, number, part=""):
    return pick([
        f"VIR SEPA {client.upper()[:14]} FAC 2025-{number:04d}{part}",
        f"PRLV FACT2025{number:04d}{part} {client}",
        f"CB {client} F/2025/{number:04d}{part}",
        f"VIREMENT {client.upper()} FACTURE N {number:04d} DE 2025{part}",
        f"VIR INST REF fac{number}/2025{part} {client}",
    ])


clients = [f"{a} {b}" for a in ("Atelier", "Garage", "Cabinet", "Ferme", "Studio", "Librairie", "Menuiserie")
           for b in ("Lemoine", "Rossi", "du Port", "Vasseur", "des Halles", "Okafor", "Meyer", "Saint-Jean")]
numbers = list(range(1, 7001))
odd = []
while len(odd) < 85:
    number = pick(numbers)
    if number not in odd:
        odd.append(number)
no_book, no_bank, twice, wrong = set(odd[:31]), set(odd[31:55]), set(odd[55:68]), set(odd[68:])
books, bank = [], []
for number in numbers:
    client, day, month, cents = pick(clients), num(1, 28), num(1, 12), num(900, 1900000)
    if number not in no_book:
        written = cents
        if number in wrong:
            text = str(cents)
            place = next(i for i in range(len(text) - 1) if text[i] != text[i + 1])
            written = int(text[:place] + text[place + 1] + text[place] + text[place + 2:]) if text[place + 1] != "0" or place else cents + 9
        line = [f"FAC-2025-{number:04d}", f"2025-{month:02d}-{day:02d}", client, f"{written / 100:.2f}"]
        books += [line, line] if number in twice else [line]
    if number not in no_bank:
        if number not in wrong and rng.random() < 0.03:
            half = num(100, cents - 100)
            bank.append([bank_date(day, month), label(client, number, " 1/2"), money(half)])
            bank.append([bank_date(min(28, day + 3), month), label(client, number, " 2/2"), money(cents - half)])
        else:
            bank.append([bank_date(day, month), label(client, number), money(cents)])
for _ in range(240):
    bank.append([bank_date(num(1, 28), num(1, 12)), pick(["FRAIS TENUE DE COMPTE", "COTISATION CARTE 2025", "INTERETS DEBITEURS"]), "-" + money(num(90, 4000))])
for lines in (books, bank):
    for i in range(len(lines) - 1, 0, -1):
        j = int(rng.random() * (i + 1))
        lines[i], lines[j] = lines[j], lines[i]
for name, head, lines in (("books.csv", ["reference", "date", "customer", "amount"], books), ("bank.csv", ["date", "label", "amount"], bank)):
    with open(name, "w", newline="") as file:
        csv.writer(file, delimiter=";").writerows([head] + lines)
