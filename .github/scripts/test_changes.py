#!/usr/bin/env python3
"""What `changes.py` runs for which files."""

import unittest

from changes import CHECKS, needed, released


class Needed(unittest.TestCase):
    def check(self, files, *checks):
        self.assertEqual(needed(files), set(checks))

    def test_documentation_builds_nothing(self):
        self.check(["README.md", "CHANGELOG.md", "website/src/links.ts", "docs/GUIDE.md", "docs/images/home.png", "LICENSE", ".github/pull_request_template.md"])

    def test_each_part_runs_its_own(self):
        self.check(["rift/ui/src/Home.tsx"], "ui")
        self.check(["rift/crates/core/src/keys.rs"], "core", "desktop")
        self.check(["rift/desktop/src/cli.rs"], "desktop")
        self.check(["supabase/migrations/1_new.sql"], "accounts")
        self.check(["qml/ui/GameGrid.qml"], "qt")
        self.check(["README.md", "src/Scanner.cpp"], "qt")

    def test_dependencies_are_tried_on_clean_systems(self):
        self.check(["rift/Cargo.lock"], "core", "desktop", "package")
        self.check(["rift/package.sh"], "package")
        self.check(["rift/package-windows.ps1", "rift/windows_smoke.py"], "package")
        self.check(["CMakeLists.txt"], "qt", "qt_package")

    def test_the_unknown_runs_everything(self):
        self.check(["something/new.txt"], *CHECKS)
        self.check([".github/workflows/ci.yml"], *CHECKS)

    def test_main_packages_what_changed(self):
        self.assertEqual(released({"ui"}), {"ui", "package"})
        self.assertEqual(released({"qt"}), {"qt", "qt_package"})
        self.assertEqual(released(set()), set())


if __name__ == "__main__":
    unittest.main()
