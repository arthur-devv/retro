#!/usr/bin/env python3
"""Versions, notes and the order in which a release is published."""

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import release
from release import Problem

RELEASED = "# Release notes\n\n## Rift v0.9.0 (public beta)\n\n- **Home.** One page.\n\n## Rift v0.8.0\n\n- Old.\n\n" \
    "## Unreleased\n\n- Of the Qt app.\n"
MAIN = "# Release notes\n\n## Unreleased\n\n- **Fix.** It starts\n  again. [How](docs/GUIDE.md#start)\n- Two.\n\n" + \
    RELEASED.split("\n\n", 1)[1]


def out(tag, draft=False, **more):
    return {"id": 1, "tag_name": tag, "draft": draft, "author": {"login": "github-actions[bot]"}, "assets": [], **more}


class Versions(unittest.TestCase):
    def test_the_newest_one_counts(self):
        listed = [out("v1.0.0"), out("rift-v0.9.0"), out("rift-v0.10.0"), out("rift-v0.11.0", draft=True),
                  out("rift-v0.12.0-test")]
        self.assertEqual(release.newest(listed), "0.10.0")

    def test_only_newer_ones_that_rift_understands(self):
        release.check_version("0.9.1", "0.9.0")
        release.check_version("0.10.0", "0.9.9")
        for version in ("0.9.0", "0.8.9", "0.9", "0.9.01", "0.9.1-beta", "0.9.1; echo"):
            with self.assertRaises(Problem, msg=version):
                release.check_version(version, "0.9.0")

    def test_the_manifests_still_look_as_expected(self):
        files = [(release.ROOT / f"rift/Cargo.{e}").read_text() for e in ("toml", "lock")]
        manifest, lock = release.replace_version(*files, "987.6.5")
        self.assertEqual(manifest.count('"987.6.5"'), 1)
        self.assertEqual(lock.count('"987.6.5"'), 3)
        self.assertIn(release.channel(), ("beta", "stable"))


class Changelog(unittest.TestCase):
    def test_closes_what_is_unreleased(self):
        new = release.changes(MAIN, RELEASED)
        self.assertEqual(new, ["- **Fix.** It starts\n  again. [How](docs/GUIDE.md#start)", "- Two."])
        text = release.close(MAIN, RELEASED, ("## Rift v0.9.1", "\n".join(new)))
        self.assertEqual(text, MAIN.replace("## Unreleased", "## Rift v0.9.1", 1))

    def test_main_need_not_know_the_last_release(self):
        first = release.close(MAIN, RELEASED, ("## Rift v0.9.1", "\n".join(release.changes(MAIN, RELEASED))))
        self.assertEqual(release.changes(MAIN, first), [])
        later = MAIN.replace("- **Fix.**", "- Three.\n- **Fix.**")
        self.assertEqual(release.changes(later, first), ["- Three."])
        second = release.close(later, first, ("## Rift v0.9.2", "- Three."))
        self.assertEqual([h for h, _ in release.split(second)[1]],
                         ["## Rift v0.9.2", "## Rift v0.9.1", "## Rift v0.9.0 (public beta)", "## Rift v0.8.0",
                          "## Unreleased"])
        # And once it does, nothing is there twice.
        self.assertEqual(release.close(second, second, None), second)


class Publishing(unittest.TestCase):
    """With a GitHub that only remembers what it was asked."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        for name in release.names("0.9.1"):
            (self.folder / name).write_text(name)
        for sums, packages in (("SHA256SUMS", ("Rift-x86_64.AppImage", "rift-0.9.1-linux-x86_64.tar.gz")),
                               ("SHA256SUMS-windows", ("Rift_0.9.1_x64-setup.exe", "Rift_0.9.1_x64-portable.zip"))):
            (self.folder / sums).write_text("".join(f"{release.digest(self.folder / p)}  {p}\n" for p in packages))
        self.files = {p.name: release.digest(p) for p in self.folder.iterdir()}
        self.listed = [out("rift-v0.9.0")]
        self.asked = []
        self.damage = self.refuse = None
        for name, value in {
            "run": self.run_, "releases": lambda: self.listed, "commit": lambda v: "c0ffee", "website": lambda r: None,
            "notes": lambda *a: "notes", "reachable": lambda r: self.asked.append("reachable"),
            "shown_as_latest": lambda t: self.asked.append("latest"),
        }.items():
            patcher = patch.object(release, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)
        environment = patch.dict(os.environ, {"GITHUB_RUN_ID": "7"})
        environment.start()
        self.addCleanup(environment.stop)

    def assets(self):
        return [{"name": n, "state": "uploaded", "digest": f"sha256:{'bad' if n == self.damage else d}", "size": 1}
                for n, d in self.files.items()]

    def run_(self, *command, **options):
        asked = " ".join(map(str, command))
        kind = next((k for k, v in {
            "create": "releases --input", "upload": "release upload", "delete": "-X DELETE", "publish": "draft=false",
            "tag": ":refs/tags/", "trial": "refs/rehearsal",
        }.items() if v in asked), "look")
        self.asked.append(kind)
        if kind == self.refuse:
            raise Problem("refused")
        if kind == "create":
            self.created = json.loads(options["input"])
        if kind == "publish":
            self.published = command
        answer = out("rift-v0.9.1", draft=kind != "publish", assets=self.assets(), html_url="x")
        return json.dumps(answer) if command[:2] == ("gh", "api") else ""

    def test_people_get_it_last(self):
        release.publish("0.9.1", self.folder, False)
        self.assertEqual(self.asked, ["create", "upload", "look", "tag", "publish", "reachable", "latest"])
        self.assertTrue(self.created["draft"])
        # GitHub refuses to make a pre-release the latest one.
        self.assertFalse(self.created["prerelease"])
        self.assertIn("make_latest=true", self.published)

    def test_a_rehearsal_leaves_nothing(self):
        release.publish("0.9.1", self.folder, True)
        self.assertEqual(self.asked, ["create", "upload", "look", "trial", "trial", "delete"])
        self.assertEqual(self.created["tag_name"], "rift-rehearsal-7")

    def test_a_damaged_upload_is_removed(self):
        self.damage = "Rift_0.9.1_x64-setup.exe"
        with self.assertRaisesRegex(Problem, "did not receive"):
            release.publish("0.9.1", self.folder, False)
        self.assertEqual(self.asked, ["create", "upload", "look", "delete"])

    def test_a_tag_that_is_taken_stops_it(self):
        self.refuse = "tag"
        with self.assertRaises(Problem):
            release.publish("0.9.1", self.folder, False)
        self.assertEqual(self.asked[-2:], ["tag", "delete"])

    def test_what_may_be_out_is_never_removed(self):
        self.refuse = "publish"
        with self.assertRaises(Problem):
            release.publish("0.9.1", self.folder, False)
        self.assertEqual(self.asked[-1], "publish")

    def test_a_second_time_changes_nothing(self):
        self.listed.append(out("rift-v0.9.1", assets=self.assets()))
        release.publish("0.9.1", self.folder, False)
        self.assertEqual(self.asked, ["reachable"])
        self.damage = "SHA256SUMS"
        self.listed[-1]["assets"] = self.assets()
        with self.assertRaisesRegex(Problem, "other files"):
            release.publish("0.9.1", self.folder, False)

    def test_only_its_own_drafts_are_replaced(self):
        self.listed.append(out("rift-v0.9.1", draft=True))
        release.publish("0.9.1", self.folder, False)
        self.assertEqual(self.asked[:2], ["delete", "create"])
        self.listed[-1]["author"]["login"] = "someone"
        with self.assertRaisesRegex(Problem, "a person made"):
            release.publish("0.9.1", self.folder, False)

    def test_all_files_or_none(self):
        (self.folder / "Rift-x86_64.AppImage").write_text("changed")
        with self.assertRaisesRegex(Problem, "not the ones"):
            release.publish("0.9.1", self.folder, False)
        (self.folder / "Rift-x86_64.AppImage").unlink()
        with self.assertRaisesRegex(Problem, "missing"):
            release.publish("0.9.1", self.folder, False)
        self.assertEqual(self.asked, [])


if __name__ == "__main__":
    unittest.main()
