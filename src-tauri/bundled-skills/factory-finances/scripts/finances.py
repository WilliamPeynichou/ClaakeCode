#!/usr/bin/env python3
"""Local, single-currency ledger of recorded Claake Code expenses and revenue.

Python standard library only. No network, no bank connection, no forecasts:
summaries add up the entries that were recorded for the month. Recurrence is a
label that reminds the user an entry repeats; it never creates entries by itself.
"""
import argparse
import calendar
import csv
from datetime import date
from decimal import Decimal
import json
import os
from pathlib import Path
import re
import sqlite3
import stat
import sys

CATEGORIES = ("cloudflare", "vercel", "apple", "providers", "other")
RECURRENCES = ("none", "monthly", "yearly")
MAX_CENTS = 9223372036854775807
FIELDS = ("id", "date", "kind", "category", "amount", "currency", "description", "recurrence")


def default_db():
    if sys.platform == "darwin":
        base = Path.home() / "Library" / "Application Support"
    elif os.name == "nt":
        base = Path(os.environ.get("APPDATA", Path.home() / "AppData" / "Roaming"))
    else:
        base = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config"))
    return base / "claakecode" / "factory-finances" / "ledger.sqlite3"


def valid_date(value):
    if not isinstance(value, str) or not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", value):
        raise ValueError("date must be YYYY-MM-DD")
    try:
        date.fromisoformat(value)
    except ValueError:
        raise ValueError(f"date {value} does not exist") from None
    return value


def month_bounds(value):
    if not re.fullmatch(r"[0-9]{4}-[0-9]{2}", value):
        raise ValueError("month must be YYYY-MM")
    first = date.fromisoformat(value + "-01")
    last = first.replace(day=calendar.monthrange(first.year, first.month)[1])
    return first.isoformat(), last.isoformat()


def cents(value):
    # No exponent, comma, sign, rounding or float conversion.
    if not isinstance(value, str) or not re.fullmatch(r"[0-9]{1,17}(?:\.[0-9]{1,2})?", value):
        raise ValueError("amount must be a positive decimal with at most two fractional digits")
    result = int(Decimal(value) * 100)
    if not 0 < result <= MAX_CENTS:
        raise ValueError("amount must be positive and fit SQLite integer cents")
    return result


def money(value):
    sign = "-" if value < 0 else ""
    whole, fraction = divmod(abs(value), 100)
    return f"{sign}{whole}.{fraction:02d}"


def currency_code(value):
    if not re.fullmatch(r"[A-Z]{3}", value):
        raise ValueError("currency must be three uppercase letters; only two-decimal units are supported")
    return value


def outside_git(path):
    # Ledger data and exports must never be committed by accident.
    path = Path(path).expanduser().absolute()
    if any((parent / ".git").exists() for parent in path.parents):
        raise ValueError(f"{path} is inside a git work tree; choose a path outside any repository")
    return path


def private_parent(path):
    # Only chmod newly created directories, never a shared existing parent.
    if not path.exists():
        private_parent(path.parent)
        path.mkdir(mode=0o700)


def private_file(path, create=False):
    path = Path(path).expanduser().absolute()
    if create:
        private_parent(path.parent)
        flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL
    else:
        flags = os.O_RDONLY
    flags |= getattr(os, "O_NOFOLLOW", 0)
    if path.is_symlink():
        raise ValueError("symlink files are not allowed")
    fd = os.open(path, flags, 0o600)
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise ValueError("a regular file is required")
        if os.name == "posix":
            os.fchmod(fd, 0o600)
    finally:
        os.close(fd)
    return path


class Ledger:
    @classmethod
    def create(cls, path, currency):
        currency_code(currency)
        path = private_file(path, create=True)  # never overwrites an existing database
        connection = sqlite3.connect(path)
        try:
            with connection:
                connection.execute("CREATE TABLE settings (id INTEGER PRIMARY KEY CHECK(id=1), currency TEXT NOT NULL, version INTEGER NOT NULL)")
                connection.execute("INSERT INTO settings VALUES (1, ?, 1)", (currency,))
                connection.execute("""CREATE TABLE entries (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    date TEXT NOT NULL,
                    kind TEXT NOT NULL CHECK(kind IN ('revenue', 'expense')),
                    category TEXT NOT NULL CHECK(category IN ('cloudflare', 'vercel', 'apple', 'providers', 'other')),
                    amount_cents INTEGER NOT NULL CHECK(typeof(amount_cents)='integer' AND amount_cents > 0),
                    description TEXT NOT NULL,
                    recurrence TEXT NOT NULL CHECK(recurrence IN ('none', 'monthly', 'yearly'))
                )""")
        finally:
            connection.close()

    def __init__(self, path):
        path = private_file(path)
        self.connection = sqlite3.connect(path.as_uri() + "?mode=rw", uri=True)
        self.connection.row_factory = sqlite3.Row
        try:
            settings = self.connection.execute("SELECT currency, version FROM settings WHERE id=1").fetchone()
            if settings is None or settings["version"] != 1:
                raise ValueError("unsupported ledger schema")
            self.currency = currency_code(settings["currency"])
        except Exception:
            self.connection.close()
            raise

    def close(self):
        self.connection.close()

    def _values(self, entry):
        valid_date(entry["date"])
        if entry["kind"] not in ("revenue", "expense"):
            raise ValueError("kind must be revenue or expense")
        if entry["category"] not in CATEGORIES:
            raise ValueError("unknown category")
        if entry["recurrence"] not in RECURRENCES:
            raise ValueError("unknown recurrence")
        if not isinstance(entry["description"], str) or len(entry["description"]) > 500:
            raise ValueError("description must be text of at most 500 characters")
        return (entry["date"], entry["kind"], entry["category"], cents(entry["amount"]), entry["description"], entry["recurrence"])

    def add(self, date, kind, category, amount, description="", recurrence="none"):
        values = self._values(dict(date=date, kind=kind, category=category, amount=amount, description=description, recurrence=recurrence))
        with self.connection:
            cursor = self.connection.execute("INSERT INTO entries (date,kind,category,amount_cents,description,recurrence) VALUES (?,?,?,?,?,?)", values)
        return cursor.lastrowid

    def _record(self, row):
        return dict(id=row["id"], date=row["date"], kind=row["kind"], category=row["category"], amount=money(row["amount_cents"]), currency=self.currency, description=row["description"], recurrence=row["recurrence"])

    def rows(self, month=None):
        if month is None:
            rows = self.connection.execute("SELECT * FROM entries ORDER BY date,id")
        else:
            first, last = month_bounds(month)
            rows = self.connection.execute("SELECT * FROM entries WHERE date BETWEEN ? AND ? ORDER BY date,id", (first, last))
        return [self._record(row) for row in rows]

    def update(self, entry_id, **changes):
        allowed = {"date", "kind", "category", "amount", "description", "recurrence"}
        if not changes or not changes.keys() <= allowed:
            raise ValueError("provide at least one editable field")
        with self.connection:
            self.connection.execute("BEGIN IMMEDIATE")
            row = self.connection.execute("SELECT * FROM entries WHERE id=?", (entry_id,)).fetchone()
            if row is None:
                raise ValueError("entry not found")
            entry = self._record(row)
            entry.update(changes)
            values = self._values(entry)
            self.connection.execute("UPDATE entries SET date=?,kind=?,category=?,amount_cents=?,description=?,recurrence=? WHERE id=?", values + (entry_id,))

    def delete(self, entry_id):
        with self.connection:
            cursor = self.connection.execute("DELETE FROM entries WHERE id=?", (entry_id,))
            if cursor.rowcount != 1:
                raise ValueError("entry not found")

    def summary(self, month):
        first, last = month_bounds(month)
        totals = {kind: {} for kind in ("revenue", "expense")}
        for row in self.connection.execute(
            "SELECT kind, category, SUM(amount_cents) AS total FROM entries WHERE date BETWEEN ? AND ? GROUP BY kind, category ORDER BY category",
            (first, last),
        ):
            totals[row["kind"]][row["category"]] = row["total"]
        revenue, expenses = sum(totals["revenue"].values()), sum(totals["expense"].values())
        count = self.connection.execute("SELECT COUNT(*) FROM entries WHERE date BETWEEN ? AND ?", (first, last)).fetchone()[0]
        return dict(
            month=month, currency=self.currency, revenue=money(revenue), expenses=money(expenses), balance=money(revenue - expenses),
            revenue_by_category={key: money(value) for key, value in totals["revenue"].items()},
            expenses_by_category={key: money(value) for key, value in totals["expense"].items()},
            entries=count,
        )

    def export(self, output, month=None):
        records = self.rows(month)
        path = private_file(output, create=True)  # refuses overwrite
        with path.open("w", encoding="utf-8", newline="") as handle:
            writer = csv.DictWriter(handle, fieldnames=FIELDS)
            writer.writeheader()
            for row in records:
                # Prevent spreadsheet formula evaluation in free text.
                text = row["description"]
                if text.lstrip().startswith(("=", "+", "-", "@")) or text.startswith(("\t", "\r", "\n")):
                    row["description"] = "'" + text
                writer.writerow(row)
        return len(records)


def parser():
    result = argparse.ArgumentParser(description=__doc__)
    result.add_argument("--db", type=Path, default=None, help="database path (default: user app config; place before the command)")
    commands = result.add_subparsers(dest="command", required=True)
    init = commands.add_parser("init", help="create a ledger, never overwrite")
    init.add_argument("--currency", required=True, help="one uppercase three-letter, two-decimal currency, e.g. EUR")
    for name in ("add", "update"):
        command = commands.add_parser(name, help="explicit write operation; update requires prior user confirmation in the skill")
        if name == "update":
            command.add_argument("id", type=int)
        command.add_argument("--date", required=name == "add")
        command.add_argument("--kind", choices=("revenue", "expense"), required=name == "add")
        command.add_argument("--category", choices=CATEGORIES, required=name == "add")
        command.add_argument("--amount", required=name == "add")
        command.add_argument("--description", default="" if name == "add" else None)
        command.add_argument("--recurrence", choices=RECURRENCES, default="none" if name == "add" else None)
        if name == "update":
            command.add_argument("--yes", action="store_true", required=True, help="the user explicitly confirmed this overwrite")
    listing = commands.add_parser("list", help="list recorded entries as JSON")
    listing.add_argument("--month")
    delete = commands.add_parser("delete", help="explicit deletion; confirm with user before invoking")
    delete.add_argument("id", type=int)
    delete.add_argument("--yes", action="store_true", required=True, help="the user explicitly confirmed this deletion")
    summary = commands.add_parser("summary", help="actual recorded totals only, never forecasts")
    summary.add_argument("--month", required=True)
    export = commands.add_parser("export", help="private CSV file; refuses existing paths")
    export.add_argument("--output", type=Path, required=True)
    export.add_argument("--month")
    return result


def main(argv=None):
    arguments = parser().parse_args(argv)
    try:
        path = outside_git(arguments.db if arguments.db is not None else default_db())
        if arguments.command == "init":
            Ledger.create(path, arguments.currency)
            output = {"initialized": True, "currency": arguments.currency}
        else:
            ledger = Ledger(path)
            try:
                if arguments.command == "add":
                    output = {"id": ledger.add(**{key: getattr(arguments, key) for key in ("date", "kind", "category", "amount", "description", "recurrence")})}
                elif arguments.command == "update":
                    ledger.update(arguments.id, **{key: getattr(arguments, key) for key in ("date", "kind", "category", "amount", "description", "recurrence") if getattr(arguments, key) is not None})
                    output = {"updated": arguments.id}
                elif arguments.command == "delete":
                    ledger.delete(arguments.id)
                    output = {"deleted": arguments.id}
                elif arguments.command == "list":
                    output = ledger.rows(arguments.month)
                elif arguments.command == "summary":
                    output = ledger.summary(arguments.month)
                else:
                    output = {"exported": ledger.export(outside_git(arguments.output), arguments.month)}
            finally:
                ledger.close()
        print(json.dumps(output, ensure_ascii=False))
        return 0
    except (OSError, sqlite3.Error, ValueError) as error:
        if isinstance(error, ValueError):
            message = str(error)
        elif isinstance(error, FileExistsError):
            message = "file already exists; refusing overwrite"
        elif isinstance(error, FileNotFoundError):
            message = "file not found; initialize the ledger first"
        else:
            message = "local file or database operation failed"
        print("error: " + message, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
