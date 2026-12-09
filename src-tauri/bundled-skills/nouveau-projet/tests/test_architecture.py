import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

RESOURCE = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("guard", RESOURCE / "scripts/check_architecture.py")
guard = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(guard)


class ArchitectureTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.rules = {"version": 1, "sourceRoots": ["src"],
                      "layers": {"domain": ["src/domain/**"], "infra": ["src/infra/**"]},
                      "allowedDependencies": {"domain": ["domain"], "infra": ["infra", "domain"]},
                      "aliases": {"@/": "src/"},
                      "placement": [{"glob": "**/*.entity.*", "layer": "domain"}], "exceptions": []}

    def write(self, name, text="export const value = 1;\n"):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def check(self):
        return guard.Checker(self.root, self.rules).run()

    def test_valid_alias_reexport_dynamic_literal_and_multiline(self):
        self.write("src/domain/value.ts")
        self.write("src/infra/index.ts", """import type {
          Value
        } from '@/domain/value.js';
        export { value } from '../domain/value.js';
        const v = import('../domain/value.js');
        const x = require('../domain/value.js');
        """)
        self.assertEqual(self.check(), ([], []))

    def test_bad_dependency(self):
        self.write("src/infra/db.ts")
        self.write("src/domain/item.ts", "import '../infra/db';")
        errors, _ = self.check()
        self.assertTrue(any("dependency" in error for error in errors))

    def test_misplaced_file(self):
        self.write("src/infra/item.entity.ts")
        errors, _ = self.check()
        self.assertTrue(any("placement" in error for error in errors))

    def test_comments_and_strings_are_not_imports(self):
        self.write("src/domain/item.ts", """// import '../infra/no';
        /* export {x} from '../infra/no'; */
        const x = "import '../infra/no'";
        """)
        self.assertEqual(self.check(), ([], []))

    def test_external_restriction(self):
        self.rules['allowedExternal'] = {'domain': []}
        self.write("src/domain/item.ts", "import { Worker } from 'cloudflare:workers';")
        self.assertTrue(any("external" in e for e in self.check()[0]))

    def test_unresolved_alias_and_local_import_fail(self):
        self.write("src/domain/item.ts", "import '@/missing'; import '../outside';")
        self.assertEqual(len(self.check()[0]), 2)

    def test_exact_package_alias_is_checked_not_treated_as_external(self):
        self.rules["aliases"] = {"@example/infra": "src/infra/", "@example/infra/": "src/infra/"}
        self.write("src/infra/index.ts")
        self.write("src/infra/db.ts")
        self.write("src/domain/a.ts", "import '@example/infra';")
        self.write("src/domain/b.ts", "import '@example/infra/db';")
        errors, _ = self.check()
        self.assertEqual(sum("dependency" in error for error in errors), 2, errors)

    def test_unsupported_language_files_warn_instead_of_silent_pass(self):
        self.write("src/domain/item.ts")
        self.write("src/domain/View.vue", "<script>import '../infra/db'</script>")
        errors, warnings = self.check()
        self.assertFalse(errors)
        self.assertTrue(any("View.vue" in warning and "Unsupported" in warning for warning in warnings))

    def test_plain_template_interpolation_does_not_warn(self):
        self.write("src/domain/item.ts", "export const label = (name: string) => `Hello ${name}`;")
        self.assertEqual(self.check(), ([], []))

    def test_dynamic_and_template_imports_warn(self):
        self.write("src/domain/item.ts", "const a = import(name); const b = `${import(name)}`;")
        errors, warnings = self.check()
        self.assertFalse(errors)
        self.assertGreaterEqual(len(warnings), 2)

    def test_python_absolute_relative_and_attribute_imports(self):
        self.write("src/domain/value.py", "value = 1\n")
        self.write("src/domain/other.py", "from .value import value\nfrom . import value\n")
        self.write("src/infra/run.py", "from domain.value import value\nimport domain.value\n")
        self.assertEqual(self.check(), ([], []))

    def test_python_future_import_is_not_an_external_dependency(self):
        self.rules["allowedExternal"] = {"domain": []}
        self.write("src/domain/value.py", "from __future__ import annotations\nvalue = 1\n")
        self.assertEqual(self.check(), ([], []))

    def test_python_bad_dependency_and_dynamic_warning(self):
        self.write("src/infra/db.py", "value = 1\n")
        self.write("src/domain/item.py", "from infra.db import value\n__import__('os')\n")
        errors, warnings = self.check()
        self.assertTrue(any("dependency" in error for error in errors))
        self.assertTrue(warnings)

    def test_python_syntax_error_fails(self):
        self.write("src/domain/item.py", "def nope(\n")
        self.assertTrue(any("parse" in e for e in self.check()[0]))

    def test_exclusions_and_symlinks(self):
        self.write("src/domain/item.ts")
        for directory in ["node_modules", ".git", "build", "dist", "target"]:
            self.write(f"src/{directory}/bad.ts", "import '../bad';")
        outside = self.write("outside/bad.ts", "import '../missing';")
        (self.root / "src/domain/link.ts").symlink_to(outside)
        (self.root / "src/linked").symlink_to(self.root / "outside", target_is_directory=True)
        checker = guard.Checker(self.root, self.rules)
        self.assertEqual(checker.files, {"src/domain/item.ts"})
        self.assertEqual(checker.warnings, [])
        self.assertEqual(checker.run(), ([], []))

    def test_explicit_exception_exact_file_target_and_reason(self):
        self.write("src/infra/db.ts")
        self.write("src/domain/item.ts", "import '../infra/db';")
        self.rules['exceptions'] = [{"file": "src/domain/item.ts", "rule": "dependency",
                                    "target": "src/infra/db.ts", "reason": "Approved migration boundary"}]
        self.assertEqual(self.check(), ([], []))
        self.rules['exceptions'][0]['target'] = 'src/infra/other.ts'
        self.assertTrue(self.check()[0])

    def test_invalid_rules_paths_and_empty_scan(self):
        self.assertTrue(self.check()[0])
        self.rules['sourceRoots'] = ['../outside']
        rules_path = self.write('architecture.rules.json', json.dumps(self.rules))
        with self.assertRaises(ValueError):
            guard.load_rules(rules_path)

    def test_cli_warnings_are_nonzero_unless_explicitly_accepted(self):
        self.write("src/domain/item.ts", "import(name);")
        self.write('architecture.rules.json', json.dumps(self.rules))
        command = [sys.executable, str(RESOURCE / 'scripts/check_architecture.py'), str(self.root), 'architecture.rules.json']
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 2, result.stderr)
        result = subprocess.run(command + ['--allow-warnings'], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_all_five_examples_pass_and_reject_bad_dependency(self):
        cases = {
            'hexagonal': ('src/modules/example/domain/example.entity.ts', 'src/modules/example/infrastructure/db.ts'),
            'mvc': ('src/models/example.model.ts', 'src/controllers/example.controller.ts'),
            'feature-based': ('src/shared/value.ts', 'src/features/example/data/value.ts'),
            'monorepo': ('packages/contract/index.ts', 'apps/api/index.ts'),
            'serverless': ('src/core/value.ts', 'src/adapters/value.adapter.ts'),
        }
        for name, (inner, outer) in cases.items():
            with self.subTest(name=name), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                for file in [inner, outer]:
                    path = root / file
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text('export const value = 1;')
                rules = guard.load_rules(RESOURCE / 'rules' / f'{name}.json')
                self.assertEqual(guard.Checker(root, rules).run(), ([], []))
                relative = __import__('os').path.relpath(root / outer, (root / inner).parent)
                (root / inner).write_text(f"import '{relative if relative.startswith('.') else './' + relative}';")
                self.assertTrue(any('dependency' in e for e in guard.Checker(root, rules).run()[0]))


if __name__ == '__main__':
    unittest.main()
