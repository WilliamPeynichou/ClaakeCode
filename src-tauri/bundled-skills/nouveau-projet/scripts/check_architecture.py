#!/usr/bin/env python3
"""Check declarative file placement and import boundaries without executing project code."""
import argparse
import ast
import json
import os
from pathlib import Path, PurePosixPath
import re
import sys

EXTENSIONS = (".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs", ".py")
EXCLUDED = {"node_modules", ".git", "build", "dist", "target", ".venv", "venv", "__pycache__"}
# Source files this guard cannot parse. They are reported, never silently treated as compliant.
UNSUPPORTED = (".vue", ".svelte", ".astro", ".go", ".rs", ".php", ".rb", ".java", ".kt", ".cs", ".swift", ".dart")


def relative(value):
    if not isinstance(value, str) or not value or "\\" in value:
        raise ValueError("Paths must be nonempty project-relative POSIX paths")
    path = PurePosixPath(value)
    if path.is_absolute() or ".." in path.parts:
        raise ValueError("Paths must stay inside the project")
    return value


def matches(path, pattern):
    # Unlike fnmatch, * does not cross a directory boundary; ** does.
    pieces = []
    i = 0
    while i < len(pattern):
        if pattern[i:i + 3] == "**/":
            pieces.append("(?:.*/)?")
            i += 3
        elif pattern[i:i + 2] == "**":
            pieces.append(".*")
            i += 2
        elif pattern[i] == "*":
            pieces.append("[^/]*")
            i += 1
        elif pattern[i] == "?":
            pieces.append("[^/]")
            i += 1
        else:
            pieces.append(re.escape(pattern[i]))
            i += 1
    return re.fullmatch("".join(pieces), path) is not None


def load_rules(path):
    rules = json.loads(path.read_text(encoding="utf-8"))
    if rules.get("version") != 1:
        raise ValueError("Rules must declare version 1")
    roots = rules["sourceRoots"]
    layers = rules["layers"]
    allowed = rules["allowedDependencies"]
    if not isinstance(roots, list) or not roots or not isinstance(layers, dict) or not layers:
        raise ValueError("sourceRoots and layers must be nonempty")
    for root in roots:
        relative(root)
    for layer, patterns in layers.items():
        if not isinstance(patterns, list) or not patterns:
            raise ValueError("Each layer needs path globs")
        for pattern in patterns:
            relative(pattern)
        deps = allowed[layer]
        if not isinstance(deps, list) or any(dep not in layers for dep in deps):
            raise ValueError("Allowed dependencies must reference defined layers")
    for rule in rules.get("placement", []):
        relative(rule["glob"])
        if rule["layer"] not in layers:
            raise ValueError("Placement must reference a defined layer")
    for alias, target in rules.get("aliases", {}).items():
        # "pkg/" -> "dir/" maps a prefix; "pkg" -> "dir/" or "file" maps one exact specifier.
        if "*" in alias or "*" in target or (alias.endswith("/") and not target.endswith("/")):
            raise ValueError("Aliases must be explicit prefixes ending in / or exact names (no wildcards)")
        relative(target)
    for layer, patterns in rules.get("allowedExternal", {}).items():
        if layer not in layers or not isinstance(patterns, list) or any(not isinstance(p, str) for p in patterns):
            raise ValueError("allowedExternal must map layers to lists of module patterns")
    for exception in rules.get("exceptions", []):
        relative(exception["file"])
        if exception["rule"] not in {"placement", "dependency", "external", "unresolved", "unclassified"}:
            raise ValueError("Unknown exception rule")
        if not isinstance(exception.get("reason"), str) or not exception["reason"].strip():
            raise ValueError("Every exception needs a reason")
        if exception["rule"] in {"dependency", "external", "unresolved"} and not exception.get("target"):
            raise ValueError("Import exceptions need an exact target")
    return rules


def source_files(root, roots):
    files, unsupported = set(), set()
    for current, dirs, names in os.walk(root, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d not in EXCLUDED and not (Path(current) / d).is_symlink())
        for name in sorted(names):
            path = Path(current) / name
            if path.is_symlink() or path.suffix not in EXTENSIONS + UNSUPPORTED:
                continue
            rel = path.relative_to(root).as_posix()
            if any(base == "." or rel.startswith(base.rstrip("/") + "/") for base in roots):
                (files if path.suffix in EXTENSIONS else unsupported).add(rel)
    return files, unsupported


def js_tokens(text):
    # Small lexical subset, not a TypeScript compiler. Comments and quoted strings
    # cannot create fake imports. Template expressions are intentionally opaque.
    tokens = []
    i = 0
    while i < len(text):
        char = text[i]
        if char.isspace():
            i += 1
        elif text[i:i + 2] == "//":
            end = text.find("\n", i)
            i = len(text) if end < 0 else end
        elif text[i:i + 2] == "/*":
            end = text.find("*/", i + 2)
            if end < 0:
                raise ValueError("Unclosed JavaScript comment")
            i = end + 2
        elif char in "\"'`":
            quote = char
            i += 1
            value = []
            escaped = False
            while i < len(text) and text[i] != quote:
                if text[i] == "\\":
                    escaped = True
                    i += 1
                    if i >= len(text):
                        break
                value.append(text[i])
                i += 1
            if i >= len(text):
                raise ValueError("Unclosed JavaScript string or template")
            tokens.append(("template" if quote == "`" else "escaped" if escaped else "string", "".join(value)))
            i += 1
        elif char.isalpha() or char in "_$":
            end = i + 1
            while end < len(text) and (text[end].isalnum() or text[end] in "_$"):
                end += 1
            tokens.append(("word", text[i:end]))
            i = end
        else:
            tokens.append(("punct", char))
            i += 1
    return tokens


def javascript_imports(text):
    tokens = js_tokens(text)
    imports, warnings = [], []
    for i, token in enumerate(tokens):
        kind, value = token
        if kind != "word" or value not in {"import", "export", "require"}:
            continue
        if i and tokens[i - 1][1] == ".":
            continue
        tail = tokens[i + 1:]
        if value == "import" and tail and tail[0][1] == ".":
            continue  # import.meta is not a dependency
        if value == "require" or (value == "import" and tail and tail[0][1] == "("):
            if len(tail) >= 3 and tail[0][1] == "(" and tail[1][0] == "string" and tail[2][1] == ")":
                imports.append(tail[1][1])
            else:
                warnings.append("Computed, escaped or nonliteral import/require is unsupported")
        elif value == "import" and tail and tail[0][0] == "string":
            imports.append(tail[0][1])
        else:
            # Static import/export declarations may span lines.
            found = False
            for j, part in enumerate(tail):
                if part[1] in {";", "import", "export", "="}:
                    break
                if part == ("word", "from"):
                    if j + 1 < len(tail) and tail[j + 1][0] == "string":
                        imports.append(tail[j + 1][1])
                        found = True
                    break
            if value == "import" and not found:
                warnings.append("Unrecognized import declaration is unsupported")
    if any(kind == "template" and "${" in value and re.search(r"\b(?:import|require)\b", value) for kind, value in tokens):
        warnings.append("import/require inside a template expression is not checked")
    # A slash may begin a regex literal containing code-like tokens. This subset
    # cannot reliably parse it, so do not claim a complete check.
    if re.search(r"(?m)(?:=|\(|:|,|return)\s*/(?![/*])", text):
        warnings.append("Regex literals are outside the supported JavaScript lexical subset")
    return imports, warnings


def python_imports(text, file):
    tree = ast.parse(text, filename=file)
    imports, warnings = [], []
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            imports.extend((alias.name, 0) for alias in node.names)
        elif isinstance(node, ast.ImportFrom):
            module = node.module or ""
            if module == "__future__":
                continue  # compiler directive, not a dependency
            if module:
                imports.append((module, node.level))
            for alias in node.names:
                if alias.name == "*":
                    warnings.append("Python star imports do not expose imported submodules")
                else:
                    imports.append(((module + "." if module else "") + alias.name, node.level))
        elif isinstance(node, ast.Call):
            func = node.func
            if (isinstance(func, ast.Name) and func.id in {"__import__", "exec", "eval"}) or (
                isinstance(func, ast.Attribute) and func.attr == "import_module"
            ):
                warnings.append("Dynamic Python imports/exec/eval are not checked")
    return imports, warnings


class Checker:
    def __init__(self, root, rules):
        self.root, self.rules = root, rules
        self.files, unsupported = source_files(root, rules["sourceRoots"])
        self.layers = {}
        self.errors = []
        self.warnings = [f"{file}: Unsupported language; placement and imports are not checked" for file in unsupported]

    def issue(self, file, rule, message, target=None):
        for exception in self.rules.get("exceptions", []):
            if exception["file"] == file and exception["rule"] == rule and exception.get("target") == target:
                return
        self.errors.append(f"{file}: {rule}: {message}")

    def resolve(self, base, python=False):
        normalized = os.path.normpath(base).replace(os.sep, "/")
        if normalized.startswith("../") or normalized == ".." or normalized.startswith("/"):
            return None
        endings = (".py", "/__init__.py") if python else EXTENSIONS[:-1] + tuple("/index" + e for e in EXTENSIONS[:-1])
        candidates = [normalized] + [normalized + ending for ending in endings]
        if not python and normalized.endswith((".js", ".jsx", ".mjs", ".cjs")):
            stem = normalized.rsplit(".", 1)[0]
            candidates.extend(stem + ext for ext in (".ts", ".tsx"))
        return next((candidate for candidate in candidates if candidate in self.files), None)

    def check_target(self, file, target, external=None):
        layer = self.layers.get(file)
        if layer is None:
            return
        if external is not None:
            allowed = self.rules.get("allowedExternal", {}).get(layer, ["**"])
            if not any(matches(external, pattern) for pattern in allowed):
                self.issue(file, "external", f"{layer} cannot import external module {external}", external)
        elif target is None:
            return
        elif self.layers.get(target) not in self.rules["allowedDependencies"][layer]:
            self.issue(file, "dependency", f"{layer} cannot import {target} ({self.layers.get(target, 'unclassified')})", target)

    def check_js(self, file, text):
        imports, warnings = javascript_imports(text)
        self.warnings.extend(f"{file}: {warning}" for warning in warnings)
        for spec in imports:
            base = None
            if spec.startswith("."):
                base = (PurePosixPath(file).parent / spec).as_posix()
            else:
                aliases = self.rules.get("aliases", {})
                if spec in aliases and not spec.endswith("/"):
                    base = aliases[spec]
                for alias in sorted(aliases, key=len, reverse=True):
                    if base is None and alias.endswith("/") and spec.startswith(alias):
                        base = aliases[alias] + spec[len(alias):]
                        break
            if base is None:
                if spec.startswith(("/", "#")) or spec.startswith("@/"):
                    self.issue(file, "unresolved", f"Declare an alias for {spec}", spec)
                else:
                    self.check_target(file, None, external=spec)
            else:
                target = self.resolve(base)
                if target is None:
                    self.issue(file, "unresolved", f"Local import {spec} is missing, excluded, symlinked or outside sourceRoots", spec)
                else:
                    self.check_target(file, target)

    def check_python(self, file, text):
        imports, warnings = python_imports(text, file)
        self.warnings.extend(f"{file}: {warning}" for warning in warnings)
        for spec, level in imports:
            module = spec.replace(".", "/")
            if level:
                parent = PurePosixPath(file).parent
                for _ in range(level - 1):
                    parent = parent.parent
                base = (parent / module).as_posix()
                target = self.resolve(base, python=True)
                if target is None:
                    # `from .module import symbol`: symbol is not necessarily a submodule.
                    target = self.resolve(base.rsplit("/", 1)[0], python=True) if "/" in module else None
                if target is None:
                    self.issue(file, "unresolved", f"Unresolved relative Python import {'.' * level}{spec}", '.' * level + spec)
                else:
                    self.check_target(file, target)
            else:
                bases = [module] + [(PurePosixPath(root) / module).as_posix() for root in self.rules["sourceRoots"]]
                target = next((found for base in bases if (found := self.resolve(base, python=True))), None)
                if target is None and "." in spec:
                    # Imported attributes may live in the parent module.
                    parent_module = module.rsplit("/", 1)[0]
                    target = next((found for root in ["."] + self.rules["sourceRoots"] if (
                        found := self.resolve((PurePosixPath(root) / parent_module).as_posix(), python=True)
                    )), None)
                if target is not None:
                    self.check_target(file, target)
                else:
                    self.check_target(file, None, external=spec)

    def run(self):
        for file in sorted(self.files):
            layers = [name for name, patterns in self.rules["layers"].items() if any(matches(file, p) for p in patterns)]
            if len(layers) != 1:
                self.issue(file, "unclassified", f"Expected one layer, found {layers}")
            else:
                self.layers[file] = layers[0]
            for placement in self.rules.get("placement", []):
                if matches(file, placement["glob"]) and self.layers.get(file) != placement["layer"]:
                    self.issue(file, "placement", f"{placement['glob']} belongs in {placement['layer']}")
        for file in sorted(self.files):
            try:
                text = (self.root / file).read_text(encoding="utf-8")
                if file.endswith(".py"):
                    self.check_python(file, text)
                else:
                    self.check_js(file, text)
            except (ValueError, SyntaxError, UnicodeError) as error:
                self.errors.append(f"{file}: parse: {error}")
        if not self.files:
            self.errors.append("No supported source files found; check sourceRoots")
        return list(dict.fromkeys(self.errors)), sorted(set(self.warnings))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("rules", type=Path, help="Rules path relative to project root")
    parser.add_argument("--allow-warnings", action="store_true", help="Explicitly accept incomplete syntax coverage")
    args = parser.parse_args(argv)
    try:
        root = args.root.resolve(strict=True)
        relative(args.rules.as_posix())
        path = root / args.rules
        if any(part.is_symlink() for part in [path] + list(path.parents) if part != root.parent):
            raise ValueError("Rules path must not use symlinks")
        rules = load_rules(path)
        checker = Checker(root, rules)
        errors, warnings = checker.run()
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"ERROR: {error}", file=sys.stderr)
        return 1
    for error in errors:
        print("ERROR: " + error, file=sys.stderr)
    for warning in warnings:
        print("WARNING: " + warning, file=sys.stderr)
    if errors:
        return 1
    if warnings and not args.allow_warnings:
        print("Incomplete syntax coverage; review warnings (or explicitly use --allow-warnings).", file=sys.stderr)
        return 2
    print(f"Architecture check: {len(checker.files)} files, {len(warnings)} warnings, no violations.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
