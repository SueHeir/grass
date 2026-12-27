#!/usr/bin/env python3
"""Check that `miri_select.py` runs doubtful test files and refuses doubtful library edits."""

import unittest

import miri_select

USE = "use grass_multi::{OuterIteration, Relaxation};\n"
RELAX = "crates/grass_multi/src/relax.rs"
ITERATIVE = "crates/grass_scheduler/src/iterative.rs"
MULTI = "crates/grass_multi/src/multi.rs"
MULTI_LIB = "crates/grass_multi/src/lib.rs"

SKIPPED = {
    "listed items": USE + "use std::fmt;\n#[test]\nfn t() { assert_eq!(f::<2>(), f64::from(2)); }\n",
    "multi-line import": "use grass_scheduler::iterative::{\n    picard_iteration, LinearOperator,\n};\n",
}

RUN = {
    "no grass import": "#[test]\nfn t() {}\n",
    "reaches unsafe code": USE + "use grass_multi::{MultiAppExt, SubApps};\n",
    "unlisted name in the group": "use grass_multi::{LocalTransport, OuterIteration};\n",
    "glob": "use grass_multi::*;\n",
    "renamed item": "use grass_multi::{OuterIteration as LocalTransport, Relaxation};\n",
    "renamed crate": USE + "use grass_scheduler as gs;\n",
    "full path": USE + "fn f() { grass_multi::LocalTransport::pair(); }\n",
    "path into another crate": USE + "fn f() { toml::from_str(); }\n",
    "absolute path": USE + "fn f() { ::toml::from_str(); }\n",
    "mod common": USE + "mod common;\n",
    "mod after a comment": USE + "/* helpers */ mod common;\n",
    "raw mod name": USE + "mod r#common;\n",
    "mod with macro_use": USE + "#[macro_use] mod common;\n",
    "mod in a function": USE + "fn f() { mod common; }\n",
    "include": USE + 'include!("x.rs");\n',
    "spaced include": USE + 'include ! ("x.rs");\n',
    "renamed include": USE + 'use std::include as inc;\ninc!("x.rs");\n',
    "own macro": USE + "macro_rules! m { () => {} }\n",
    "unknown macro": USE + "fn f() { m!(); }\n",
    "extern crate": USE + "extern crate toml;\n",
    "own unsafe": USE + "fn f() { unsafe { g() } }\n",
}

REFUSED = {
    "unsafe in relax.rs": (RELAX, "fn z() { unsafe { g() } }\n"),
    "unsafe in iterative.rs": (ITERATIVE, "fn z() { unsafe { g() } }\n"),
    "trait imported for its methods": (RELAX, "use crate::multi::FastNorm;\n"),
    "helper module": (RELAX, "fn z() { crate::helper::z() }\n"),
    "parent module": (RELAX, "use super::*;\n"),
    "renamed crate": (RELAX, "use grass_scheduler as gs;\n"),
    "path into another crate": (ITERATIVE, "fn z() { toml::z() }\n"),
    "submodule": (ITERATIVE, "mod k;\n"),
    "macro from lib.rs": (RELAX, "fn z() { fast_norm!(); }\n"),
    "allowed macro redefined": (MULTI_LIB, "macro_rules! vec { () => {} }\n"),
    "impl in another file": (MULTI, "impl OuterIteration { fn z() {} }\n"),
    "Drop in another file": (MULTI, "impl Drop for crate::OuterIteration { fn drop(&mut self) {} }\n"),
    "operator in another file": (MULTI, "impl<T> LinearOperator\n    for Vec<T>\n{\n}\n"),
    "conversion from an array": (MULTI, "impl From<[f64; 2]> for crate::OuterIteration {}\n"),
    "impl through an alias": (MULTI, "type O = crate::OuterIteration;\n"),
    "impl through a renamed import": (MULTI, "use crate::OuterIteration as O;\n"),
    "other type under a listed name": (MULTI_LIB, "pub use transport::LocalTransport as OuterIteration;\n"),
    "second definition": (MULTI, "pub fn picard_iteration() {}\n"),
}


class Select(unittest.TestCase):
    def test_files(self):
        for name, text in SKIPPED.items():
            with self.subTest(name):
                self.assertIsNone(miri_select.reason_to_run(text))
        for name, text in RUN.items():
            with self.subTest(name):
                self.assertIsNotNone(miri_select.reason_to_run(text))

    def test_guard(self):
        sources = miri_select.library_sources()
        self.assertEqual(miri_select.guard(sources), [])
        for name, (path, line) in REFUSED.items():
            for text in (line + sources[path], sources[path] + line):
                with self.subTest(name):
                    self.assertEqual(len(miri_select.guard({**sources, path: text})), 1)
        renamed = sources[RELAX].replace("pub struct OuterIteration", "pub struct Outer")
        self.assertIn(f"{RELAX} no longer defines OuterIteration", miri_select.guard({**sources, RELAX: renamed}))


if __name__ == "__main__":
    unittest.main()
