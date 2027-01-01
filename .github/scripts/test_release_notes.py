#!/usr/bin/env python3
"""The download section of the release notes."""

import unittest

from release_notes import START, section, with_downloads


def files(version):
    return {
        f"Rift_{version}_x64-setup.exe",
        f"Rift_{version}_x64-portable.zip",
        f"rift-{version}-linux-x86_64.tar.gz",
        "Rift-x86_64.AppImage",
    }


class Downloads(unittest.TestCase):
    def test_links_have_the_version_of_the_release(self):
        text = section("rift-v1.2.3", files("1.2.3"))
        for name in files("1.2.3"):
            self.assertIn(f"(https://github.com/arthur-devv/rift/releases/download/rift-v1.2.3/{name})", text)

    def test_no_link_to_a_missing_file(self):
        with self.assertRaisesRegex(ValueError, "setup.exe"):
            section("rift-v1.2.3", files("1.2.3") - {"Rift_1.2.3_x64-setup.exe"})
        with self.assertRaises(ValueError):
            section("v1.0.0", files("1.0.0"))

    def test_goes_first_and_keeps_the_notes(self):
        notes = "> [!WARNING]\r\n> Beta.\r\n\r\n## Downloads\r\n\r\n"
        text = with_downloads(notes, section("rift-v1.2.3", files("1.2.3")))
        self.assertTrue(text.startswith(START))
        self.assertTrue(text.endswith("\n\n" + notes))

    def test_running_again_replaces_it(self):
        old = with_downloads("Notes\n", section("rift-v1.2.3", files("1.2.3")))
        new = section("rift-v1.2.4", files("1.2.4"))
        self.assertEqual(with_downloads(old, new), new + "\n\nNotes\n")
        self.assertEqual(with_downloads(with_downloads(old, new), new), with_downloads(old, new))
        with self.assertRaises(ValueError):
            with_downloads(START + "\n\nWritten by hand", new)


if __name__ == "__main__":
    unittest.main()
