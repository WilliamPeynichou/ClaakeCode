import csv
import json
import re
from collections import Counter

books = [(row["reference"], round(float(row["amount"]) * 100)) for row in csv.DictReader(open("books.csv"), delimiter=";")]
paid = Counter()
for row in csv.DictReader(open("bank.csv"), delimiter=";"):
    label = row["label"]
    found = (re.search(r"FAC 2025-(\d{4})", label) or re.search(r"FACT2025(\d{4})", label) or re.search(r"F/2025/(\d{4})", label)
             or re.search(r"FACTURE N (\d{4}) DE 2025", label) or re.search(r"fac(\d+)/2025", label))
    if found:
        paid[f"FAC-2025-{int(found[1]):04d}"] += int(re.sub(r"[ .,]", "", row["amount"]))
count, amounts = Counter(reference for reference, _ in books), dict(books)
answer = {
    "missing_in_books": sorted(set(paid) - set(amounts)),
    "missing_in_bank": sorted(set(amounts) - set(paid)),
    "twice_in_books": sorted(reference for reference, times in count.items() if times > 1),
    "wrong_amount": sorted(reference for reference in amounts if reference in paid and paid[reference] != amounts[reference]),
}
json.dump(answer, open("report.json", "w"))
