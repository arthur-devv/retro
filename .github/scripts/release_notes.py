#!/usr/bin/env python3
"""Put the download links at the top of a release's notes: `release_notes.py rift-vVERSION`.

Running it again replaces the section and leaves the rest of the notes alone.
With --print it shows the new notes without changing the release.
"""

import json
import re
import subprocess
import sys

REPOSITORY = "arthur-devv/rift"
FILES = [
    ("Windows Installer", "Rift_{version}_x64-setup.exe", "Recommended for most Windows users."),
    ("Linux AppImage", "Rift-x86_64.AppImage", "Recommended for most Linux users. Allow it to run as a program, then open it."),
]
# For those who look for them, in one line.
OTHERS = [
    ("Windows portable ZIP", "Rift_{version}_x64-portable.zip"),
    ("Linux archive", "rift-{version}-linux-x86_64.tar.gz"),
]
# The website shows notes as plain text, so the section is found by its first
# and last line and not by hidden comments.
START = "## Download Rift"
END = "The checksums (`SHA256SUMS`) and source code under **Assets** are optional. You don't need them for a normal installation."


def section(tag, assets):
    """The section for a release, which must have every file it links to."""
    version = re.fullmatch(r"rift-v(\d+\.\d+\.\d+\S*)", tag)
    if not version:
        raise ValueError(f"{tag} is not a Rift release")
    parts = [START]
    missing = []

    def link(label, pattern):
        name = pattern.format(version=version[1])
        if name not in assets:
            missing.append(name)
        # Built from the tag, because the files of a draft have temporary addresses.
        return f"[{label}](https://github.com/{REPOSITORY}/releases/download/{tag}/{name})"

    for label, pattern, about in FILES:
        parts.append(f"### ⬇️ {link(label, pattern)}\n\n{about}")
    others = " · ".join(link(*other) for other in OTHERS)
    if missing:
        raise ValueError(f"{tag} has no {', '.join(missing)}")
    return "\n\n".join([*parts, "### macOS\n\nComing soon.", f"Other installation methods: {others}", END])


def with_downloads(body, downloads):
    if body.startswith(START):
        _, end, body = body.partition(END)
        if not end:
            raise ValueError("The download section has no known last line. Remove it from the notes and try again")
        body = body.lstrip("\r\n")
    return f"{downloads}\n\n{body}" if body else downloads


def gh(*arguments, **options):
    return subprocess.run(["gh", *arguments, "--repo", REPOSITORY], check=True, text=True, **options)


def main():
    arguments = sys.argv[1:]
    only_print = "--print" in arguments
    tags = [a for a in arguments if a != "--print"]
    if len(tags) != 1:
        sys.exit(__doc__)
    tag = tags[0]
    release = json.loads(gh("release", "view", tag, "--json", "assets,body", stdout=subprocess.PIPE).stdout)
    try:
        notes = with_downloads(release["body"], section(tag, {a["name"] for a in release["assets"]}))
    except ValueError as problem:
        sys.exit(str(problem))
    if only_print:
        print(notes)
    elif notes == release["body"]:
        print(f"{tag} already has its download section.")
    else:
        gh("release", "edit", tag, "--notes-file", "-", input=notes)


if __name__ == "__main__":
    main()
