#!/usr/bin/env python3
"""Run Miri on every test target except test files that only use the safe numerical items below."""

import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
PACKAGES = ["grass_scheduler", "grass_app", "grass_io", "grass_multi"]

# Items that reach no `unsafe` code, by the file that defines them.
LISTED = {
    "crates/grass_multi/src/relax.rs": ["OuterIteration", "Relaxation"],
    "crates/grass_scheduler/src/iterative.rs": [
        "ConvergenceState", "IterationError", "IterationReport", "LinearOperator",
        "conjugate_gradient", "picard_iteration",
    ],
}
NAME = "(?:%s)" % "|".join(name for names in LISTED.values() for name in names)
MACRO = "(?:assert|assert_eq|assert_ne|format|matches|panic|println|unreachable|vec)"

LISTED_USE = re.compile(
    rf"^use grass_(?:multi|scheduler(?:::iterative)?)::(?:{NAME}|\{{\s*{NAME}(?:,\s*{NAME})*,?\s*\}});$", re.M)
UNIT_TESTS = re.compile(r"^#\[cfg\(test\)\]\nmod \w+ \{\n.*?^\}\n", re.M | re.S)

# Text that may lead out of a file to code other than `std`; comments and strings count too.
LEADS_OUT = re.compile(
    r"\b(?:unsafe|crate|super|extern|macro_rules|include\w*|grass_\w+)\b"
    r"|\bmod\s+(?:r#)?\w+\s*[;{]"
    r"|\buse\s+(?!(?:std|core)::)\S+"
    r"|(?<![\w>])::\w+"
    r"|(?<![\w:.])(?!(?:std|core|char|str|[fiu]\d+|[iu]size)::)[a-z]\w*::(?!<)"
    rf"|\b(?!{MACRO}!)\w+![(\[{{]|\b(?!{MACRO}!)\w+! [(\[{{]")

# Text that gives a listed item or an allowed macro another meaning outside its own file.
REDEFINES = re.compile(
    rf"\b(?:struct|enum|union|trait|type|fn|as)\s+{NAME}\b|\b{NAME}\s+as\b|\bmacro_rules!\s+{MACRO}\b"
    rf"|\btype\s+\w+[^;=]*=[^;]*\b{NAME}\b|(?<![>:(,<&+=] )(?<![(<&])\bimpl\b[^{{]*\b{NAME}\b")


def reason_to_run(text):
    """Return the text that makes a test file run, or None if the file can be skipped."""
    rest = LISTED_USE.sub("", text)
    found = LEADS_OUT.search(rest)
    return found[0] if found else "no listed import" if rest == text else None


def guard(sources):
    """Return every sign in {path: text} that a listed item may reach `unsafe` code.

    Not seen: an `impl` for a listed item that a macro in another file generates. `std` is trusted.
    """
    problems = []
    for path, text in sources.items():
        if path in LISTED:
            found = re.search(r"\bunsafe\b", text) or LEADS_OUT.search(UNIT_TESTS.sub("", text))
            missing = [n for n in LISTED[path] if not re.search(rf"\b(?:struct|enum|trait|fn) {n}\b", text)]
            problems += [f"{path} no longer defines {name}" for name in missing]
        else:
            found = REDEFINES.search(text)
        if found:
            problems.append(f"{path}: `{' '.join(found[0].split())}` may lead a listed item to unsafe code; "
                            "if it cannot, reword it, else drop the item from LISTED")
    return problems + [f"{path} is missing" for path in LISTED if path not in sources]


def library_sources():
    """Return {path: text} for the library sources of every crate."""
    return {str(p.relative_to(ROOT)): p.read_text() for p in sorted(ROOT.glob("crates/*/src/**/*.rs"))}


def test_files():
    """Return (package, target name, path) for every integration test cargo knows."""
    out = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version=1"],
                         cwd=ROOT, stdout=subprocess.PIPE, check=True).stdout
    return [(package["name"], target["name"], pathlib.Path(target["src_path"]))
            for package in json.loads(out)["packages"] if package["name"] in PACKAGES
            for target in package["targets"] if "test" in target["kind"]]


def main():
    tests = test_files()
    problems = guard(library_sources())
    on_disk = {path for package in PACKAGES for path in ROOT.glob(f"crates/{package}/tests/*.rs")}
    problems += [f"{path.relative_to(ROOT)} is not a test target" for path in on_disk - {t[2] for t in tests}]
    for problem in problems:
        print(f"::error::{problem}")
    if problems:
        return 1

    kept = []
    for package, name, path in tests:
        reason = reason_to_run(path.read_text())
        kept += [name] if reason else []
        print(f"run  {package}/{name}: `{reason}`" if reason else f"skip {package}/{name}")
    print(f"Miri runs all unit and doc tests and {len(kept)} of {len(tests)} test files; "
          f"it skips {len(tests) - len(kept)}.", flush=True)

    miri = ["cargo", "miri", "test", "--no-fail-fast", *(a for p in PACKAGES for a in ("-p", p))]
    selections = [["--lib", "--bins", "--examples", *(a for n in kept for a in ("--test", n))], ["--doc"]]
    return int(any([subprocess.run([*miri, *s], cwd=ROOT).returncode for s in selections]))


if __name__ == "__main__":
    sys.exit(main())
