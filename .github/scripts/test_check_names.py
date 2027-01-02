#!/usr/bin/env python3
"""Which file names `check_names.py` refuses."""

import unittest

from check_names import problems


class Names(unittest.TestCase):
    def test_refuses_what_windows_cannot_tell_apart(self):
        for files in (
            ["rift/ui/src/home.ts", "rift/ui/src/Home.tsx"],  # Rift 0.9.0
            ["rift/ui/src/own.ts", "rift/ui/src/own.tsx"],
            ["docs/Guide.md", "docs/guide.md"],
            ["docs/a.md", "Docs/b.md"],
            ["src/aux.rs"],
            ["docs/what?.md"],
            ["docs/end."],
        ):
            self.assertEqual(len(problems(files)), 1, files)

    def test_accepts_the_rest(self):
        self.assertEqual(problems([
            "rift/ui/src/arrange.ts", "rift/ui/src/arrange.test.ts", "rift/ui/src/Home.tsx",
            "website/src/releases.ts", "website/src/project-releases.json", "website/src/Downloads.astro",
            "rift/crates/core/src/engine.rs", "rift/crates/core/src/engine/own.rs", "src/Api.cpp", "src/Api.h",
        ]), [])


if __name__ == "__main__":
    unittest.main()
