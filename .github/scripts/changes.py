#!/usr/bin/env python3
"""Decide which checks a change needs: `changes.py <base>`, or none for all.

With --main also the packages, with --release the tests of Rift alone.

Prints `name=true|false` lines for GitHub. A file that no rule knows runs
everything, so a new folder is never skipped by accident.
"""

import re
import subprocess
import sys

CHECKS = ("core", "desktop", "ui", "package", "accounts", "qt", "qt_package")
# What a release of Rift tests. It builds and starts its own packages.
RELEASE = ("core", "desktop", "ui", "accounts")
RULES = [
    # The first rule that matches a file decides.
    (r"\.github/(workflows|scripts)/", CHECKS),
    (r"rift/(Cargo\.(toml|lock)|crates/core/Cargo\.toml|desktop/Cargo\.toml)$", ("core", "desktop", "package")),
    (r"rift/crates/", ("core", "desktop")),
    (r"rift/catalogue/", ("core",)),
    (r"rift/desktop/(src/|gen/)", ("desktop",)),
    (r"rift/desktop/", ("desktop", "package")),
    (r"rift/ui/src/bindings\.ts$", ("ui", "desktop")),
    (r"rift/ui/package(-lock)?\.json$", ("ui", "package")),
    (r"rift/ui/", ("ui",)),
    (r"rift/(package(\.sh|-windows\.ps1)|appimage\.sh|licences\.py|windows_\w+\.(py|mjs)|(test_)?sign_updates\.py)$", ("package",)),
    (r"rift/\.gitignore$", ()),
    (r"supabase/", ("accounts",)),
    # These have workflows of their own.
    (r"website/", ()),
    (r"(CMakeLists\.txt$|cmake/|desktop/|tests/installed_smoke\.py$)", ("qt", "qt_package")),
    (r"(src|qml|tests)/|run$", ("qt",)),
    (r"examples/", ("qt", "package")),
    (r"[^/]+\.md$|docs/|LICENSE$|\.gitignore$|\.github/", ()),
]


def needed(files):
    checks = set()
    for file in files:
        checks |= set(next((c for rule, c in RULES if re.match(rule, file)), CHECKS))
    return checks


def released(checks):
    """On main each app that changed is also packaged and started on clean systems."""
    if checks & {"core", "desktop", "ui"}:
        checks.add("package")
    if "qt" in checks:
        checks.add("qt_package")
    return checks


def changed(base):
    out = subprocess.run(["git", "diff", "--name-only", "--no-renames", base, "HEAD"], capture_output=True, text=True)
    return out.stdout.splitlines() if out.returncode == 0 else None


def main():
    arguments = sys.argv[1:]
    main_branch = "--main" in arguments
    base = next((a for a in arguments if not a.startswith("--")), "")
    files = changed(base) if base else None
    checks = set(CHECKS) if files is None else needed(files)
    if "--release" in arguments:
        checks = set(RELEASE)
    if main_branch:
        checks = released(checks)
    for name in CHECKS:
        print(f"{name}={str(name in checks).lower()}")


if __name__ == "__main__":
    main()
