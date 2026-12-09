import csv
import importlib.util
import json
import os
from pathlib import Path
import sqlite3
import stat
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "finances.py"
SPEC = importlib.util.spec_from_file_location("finances", SCRIPT)
finances = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(finances)


class LedgerTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)
        self.db = self.dir / "private" / "ledger.sqlite3"
        finances.Ledger.create(self.db, "EUR")
        self.ledger = finances.Ledger(self.db)
        self.addCleanup(self.ledger.close)

    def test_amounts_are_exact_integer_cents(self):
        self.assertEqual(finances.cents("0.1"), 10)
        self.assertEqual(finances.cents("19.99"), 1999)
        for _ in range(10):
            self.ledger.add("2026-01-15", "expense", "providers", "0.10")
        self.ledger.add("2026-01-20", "revenue", "apple", "0.30")
        summary = self.ledger.summary("2026-01")
        self.assertEqual((summary["expenses"], summary["revenue"], summary["balance"]), ("1.00", "0.30", "-0.70"))
        stored = sqlite3.connect(self.db).execute("SELECT typeof(amount_cents), amount_cents FROM entries LIMIT 1").fetchone()
        self.assertEqual(stored, ("integer", 10))

    def test_invalid_amounts_and_dates_are_rejected(self):
        for amount in ["0", "0.00", "-1", "1.234", "1e3", "1,50", "", "NaN", "+2"]:
            with self.subTest(amount=amount), self.assertRaises(ValueError):
                self.ledger.add("2026-01-01", "expense", "other", amount)
        for value in ["2026-02-30", "2026-13-01", "26-01-01", "2026-1-1", "2026-01-01T00:00"]:
            with self.subTest(date=value), self.assertRaises(ValueError):
                self.ledger.add(value, "expense", "other", "1")
        with self.assertRaises(ValueError):
            self.ledger.add("2026-01-01", "expense", "bank", "1")
        with self.assertRaises(ValueError):
            self.ledger.summary("2026-1")

    def test_monthly_boundaries_include_first_and_last_day_only(self):
        self.ledger.add("2026-01-31", "expense", "vercel", "1.00")
        self.ledger.add("2026-02-01", "expense", "vercel", "2.00")
        self.ledger.add("2026-02-28", "revenue", "other", "5.00")
        self.ledger.add("2026-03-01", "expense", "vercel", "4.00")
        self.ledger.add("2024-02-29", "expense", "apple", "99.00")
        february = self.ledger.summary("2026-02")
        self.assertEqual((february["revenue"], february["expenses"], february["balance"], february["entries"]), ("5.00", "2.00", "3.00", 2))
        self.assertEqual(self.ledger.summary("2024-02")["expenses_by_category"], {"apple": "99.00"})
        self.assertEqual([row["date"] for row in self.ledger.rows("2026-01")], ["2026-01-31"])

    def test_summary_by_category_without_forecasting_recurrences(self):
        self.ledger.add("2026-04-01", "expense", "cloudflare", "5.00", recurrence="monthly")
        self.ledger.add("2026-04-02", "expense", "cloudflare", "1.50")
        self.ledger.add("2026-04-03", "expense", "providers", "20.00")
        summary = self.ledger.summary("2026-04")
        self.assertEqual(summary["expenses_by_category"], {"cloudflare": "6.50", "providers": "20.00"})
        self.assertEqual(self.ledger.summary("2026-05")["expenses"], "0.00")

    def test_update_and_delete(self):
        entry = self.ledger.add("2026-06-10", "expense", "other", "3.00", "domain")
        self.ledger.update(entry, amount="4.25", category="vercel")
        row = self.ledger.rows()[0]
        self.assertEqual((row["amount"], row["category"], row["description"]), ("4.25", "vercel", "domain"))
        with self.assertRaises(ValueError):
            self.ledger.update(entry, amount="-1")
        self.assertEqual(self.ledger.rows()[0]["amount"], "4.25")
        with self.assertRaises(ValueError):
            self.ledger.update(entry, currency="USD")
        with self.assertRaises(ValueError):
            self.ledger.update(999, amount="1")
        self.ledger.delete(entry)
        self.assertEqual(self.ledger.rows(), [])
        with self.assertRaises(ValueError):
            self.ledger.delete(entry)

    def test_csv_export_is_private_escaped_and_never_overwrites(self):
        self.ledger.add("2026-07-01", "expense", "other", "1.00", "=HYPERLINK(1)")
        self.ledger.add("2026-08-01", "revenue", "apple", "2.00", "sales")
        output = self.dir / "export.csv"
        self.assertEqual(self.ledger.export(output, "2026-07"), 1)
        with output.open(newline="", encoding="utf-8") as handle:
            rows = list(csv.DictReader(handle))
        self.assertEqual(rows, [{"id": "1", "date": "2026-07-01", "kind": "expense", "category": "other", "amount": "1.00",
                                 "currency": "EUR", "description": "'=HYPERLINK(1)", "recurrence": "none"}])
        with self.assertRaises(FileExistsError):
            self.ledger.export(output)

    @unittest.skipUnless(os.name == "posix", "POSIX permissions")
    def test_private_permissions_and_no_overwrite_on_init(self):
        self.assertEqual(stat.S_IMODE(self.db.stat().st_mode), 0o600)
        self.assertEqual(stat.S_IMODE(self.db.parent.stat().st_mode), 0o700)
        output = self.dir / "export.csv"
        self.ledger.export(output)
        self.assertEqual(stat.S_IMODE(output.stat().st_mode), 0o600)
        with self.assertRaises(FileExistsError):
            finances.Ledger.create(self.db, "USD")
        link = self.dir / "link.sqlite3"
        link.symlink_to(self.db)
        with self.assertRaises(ValueError):
            finances.Ledger(link)

    def test_currency_validation(self):
        for currency in ["eur", "EURO", "€", ""]:
            with self.subTest(currency=currency), self.assertRaises(ValueError):
                finances.Ledger.create(self.dir / f"other-{len(currency)}.sqlite3", currency)


class CliTests(unittest.TestCase):
    def run_cli(self, *args):
        return subprocess.run([sys.executable, str(SCRIPT), "--db", str(self.db), *args], capture_output=True, text=True)

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.dir = Path(temp.name)
        self.db = self.dir / "ledger.sqlite3"

    def test_end_to_end_with_explicit_confirmation(self):
        self.assertEqual(self.run_cli("list").returncode, 2)  # not initialized
        self.assertEqual(self.run_cli("init", "--currency", "EUR").returncode, 0)
        added = self.run_cli("add", "--date", "2026-09-05", "--kind", "expense", "--category", "cloudflare", "--amount", "5", "--recurrence", "monthly")
        self.assertEqual(json.loads(added.stdout), {"id": 1})
        self.assertNotEqual(self.run_cli("update", "1", "--amount", "6").returncode, 0)
        self.assertNotEqual(self.run_cli("delete", "1").returncode, 0)
        self.assertEqual(self.run_cli("update", "1", "--amount", "6", "--yes").returncode, 0)
        summary = json.loads(self.run_cli("summary", "--month", "2026-09").stdout)
        self.assertEqual((summary["expenses"], summary["balance"], summary["currency"]), ("6.00", "-6.00", "EUR"))
        export = self.dir / "out.csv"
        self.assertEqual(json.loads(self.run_cli("export", "--output", str(export)).stdout), {"exported": 1})
        bad = self.run_cli("add", "--date", "2026-02-30", "--kind", "expense", "--category", "other", "--amount", "1")
        self.assertEqual(bad.returncode, 2)
        self.assertIn("date", bad.stderr)
        self.assertEqual(self.run_cli("delete", "1", "--yes").returncode, 0)
        self.assertEqual(json.loads(self.run_cli("list").stdout), [])

    def test_paths_inside_git_work_trees_are_refused(self):
        repository = self.dir / "repo"
        (repository / ".git").mkdir(parents=True)
        inside = subprocess.run([sys.executable, str(SCRIPT), "--db", str(repository / "data" / "ledger.sqlite3"), "init", "--currency", "EUR"],
                                capture_output=True, text=True)
        self.assertEqual(inside.returncode, 2)
        self.assertIn("git", inside.stderr)
        self.assertFalse((repository / "data").exists())
        self.assertEqual(self.run_cli("init", "--currency", "EUR").returncode, 0)
        export = self.run_cli("export", "--output", str(repository / "out.csv"))
        self.assertEqual(export.returncode, 2)
        self.assertFalse((repository / "out.csv").exists())


if __name__ == "__main__":
    unittest.main()
