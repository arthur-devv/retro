#!/usr/bin/env python3
"""Release Rift. `.github/workflows/release.yml` runs these, one after another.

    release.py prepare 0.9.1        write the version and release notes into this checkout
    release.py publish 0.9.1 FILES  publish the packages in the folder FILES
    release.py record               bring this checkout up to date with the last release

main requires a pull request, so a release does not change it. The version and
the closed section of the changelog are in a commit on top of main that only
the tag `rift-vVERSION` points to. `record` is optional and can go into any
later pull request: the next release works either way.
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

from release_notes import section, with_downloads

ROOT = Path(__file__).resolve().parents[2]
REPOSITORY = os.environ.get("GITHUB_REPOSITORY", "arthur-devv/rift")
WEB = f"https://github.com/{REPOSITORY}"
STAMPED = ["CHANGELOG.md", "rift/Cargo.lock", "rift/Cargo.toml"]
VERSION = re.compile(r"(0|[1-9]\d{0,5})\.(0|[1-9]\d{0,5})\.(0|[1-9]\d{0,5})")
BOT = ("github-actions[bot]", "41898282+github-actions[bot]@users.noreply.github.com")


class Problem(Exception):
    """Something the person who asked for the release can act on."""


def run(*command, **options):
    done = subprocess.run([str(c) for c in command], cwd=ROOT, text=True, stdout=subprocess.PIPE, **options)
    if done.returncode:
        raise Problem(f"{' '.join(map(str, command[:4]))} failed with {done.returncode}")
    return done.stdout


def api(path, *arguments, **options):
    return json.loads(run("gh", "api", f"repos/{REPOSITORY}/{path}", *arguments, **options) or "null")


def releases():
    """All releases, and for those who may write also the drafts."""
    pages = api("releases?per_page=100", "--paginate", "--slurp")
    return [release for page in pages for release in page]


# Versions and the changelog


def number(version):
    return tuple(map(int, version.split(".")))


def newest(published):
    """The highest version of Rift that is out."""
    found = [r["tag_name"].removeprefix("rift-v") for r in published
             if not r["draft"] and r["tag_name"].startswith("rift-v")]
    return max(filter(VERSION.fullmatch, found), key=number)


def check_version(version, last):
    # Rift looks only at versions written like this.
    if not VERSION.fullmatch(version):
        raise Problem(f"{version} is not a version like 0.9.1")
    if number(version) <= number(last):
        raise Problem(f"{version} is not newer than {last}, which is out already")


def channel():
    return re.search(r'^channel = "(beta|stable)"$', (ROOT / "rift/Cargo.toml").read_text(), re.M)[1]


def replace_version(manifest, lock, version):
    manifest, found = re.subn(r'(?m)^version = "[^"]*"$', f'version = "{version}"', manifest, count=1)
    lock, locked = re.subn(r'(?m)^(name = "rift(?:-core|-catalogue)?"\nversion = )"[^"]*"$', rf'\g<1>"{version}"', lock)
    if (found, locked) != (1, 3):
        raise Problem("The versions in rift/Cargo.toml and rift/Cargo.lock are not where they were")
    return manifest, lock


def split(changelog):
    """What comes before the first section, and the sections as heading and text."""
    first, *rest = re.split(r"(?m)^(## .*)$", changelog)
    return first, [(h.strip(), t.strip()) for h, t in zip(rest[::2], rest[1::2])]


def entries(text):
    return [e.strip() for e in re.split(r"\n(?=- )|\n\s*\n", text) if e.strip()]


def unreleased(changelog):
    """The text under Unreleased at the top, and the sections below.

    The Qt app has an Unreleased of its own further down, which stays there.
    """
    sections = split(changelog)[1]
    return (sections[0][1], sections[1:]) if sections[0][0] == "## Unreleased" else ("", sections)


def changes(changelog, released):
    """What is under Unreleased and was not in the last release."""
    known = {e for _, text in split(released)[1] for e in entries(text)}
    return [e for e in entries(unreleased(changelog)[0]) if e not in known]


def close(changelog, released, top):
    """The changelog with the section `top` first and every released one below."""
    start, ours = split(changelog)[0], unreleased(changelog)[1]
    names = {h for h, _ in ours}
    missing = [s for s in unreleased(released)[1] if s[0] not in names]
    sections = ([top] if top else []) + missing + ours
    return start.rstrip() + "".join(f"\n\n{h}\n\n{t}" for h, t in sections) + "\n"


def write(version, changelog):
    texts = replace_version(*((ROOT / f"rift/Cargo.{e}").read_text() for e in ("toml", "lock")), version)
    for name, text in zip(("rift/Cargo.toml", "rift/Cargo.lock", "CHANGELOG.md"), (*texts, changelog)):
        (ROOT / name).write_text(text, encoding="utf-8", newline="\n")


def at_tag(version):
    return run("gh", "api", "-H", "Accept: application/vnd.github.raw+json",
               f"repos/{REPOSITORY}/contents/CHANGELOG.md?ref=refs/tags/rift-v{version}")


def heading(version):
    return f"## Rift v{version}" + (" (public beta)" if channel() == "beta" else "")


def prepare(version, note, rehearsal):
    last = newest(releases())
    if version == "next":
        major, minor, patch = number(last)
        version = f"{major}.{minor}.{patch + 1}"
    check_version(version, last)
    main = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    released = at_tag(last)
    new = changes(main, released)
    if note:
        new.insert(0, "- " + " ".join(note.split()).removeprefix("- "))
    if not new and rehearsal:
        new = ["- Nothing yet. This is a rehearsal."]
    if not new:
        raise Problem("CHANGELOG.md has nothing new under “Unreleased”. Add it there, or start the release with a note")
    write(version, close(main, released, (heading(version), "\n".join(new))))
    output(version=version, previous=last)
    print(f"Rift {version} ({channel()}), after {last}:\n\n" + "\n".join(new))


def record():
    last = newest(releases())
    main = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    released = at_tag(last)
    new = changes(main, released)
    write(last, close(main, released, ("## Unreleased", "\n".join(new)) if new else None))
    print(f"This checkout says now that Rift {last} is out.")


def output(**values):
    if path := os.environ.get("GITHUB_OUTPUT"):
        with open(path, "a") as file:
            file.writelines(f"{k}={v}\n" for k, v in values.items())


# Publishing


def names(version):
    """Every file a release has. The app, the website and the guides rely on these."""
    return {
        "Rift-x86_64.AppImage",
        f"rift-{version}-linux-x86_64.tar.gz",
        "SHA256SUMS",
        f"Rift_{version}_x64-setup.exe",
        f"Rift_{version}_x64-portable.zip",
        "SHA256SUMS-windows",
        *(f"rift-{version}-{p}.update" for p in ("linux-x86_64", "linux-x86_64-appimage", "windows-x86_64")),
    }


def digest(path):
    with open(path, "rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def check_files(folder, version):
    """The digest of every file, after comparing them with what the builds noted."""
    found = {p.name: digest(p) for p in folder.iterdir()}
    if set(found) != names(version):
        raise Problem(f"These files are missing or too many: {', '.join(sorted(set(found) ^ names(version)))}")
    noted = {}
    for sums in ("SHA256SUMS", "SHA256SUMS-windows"):
        noted |= {name: sha for sha, name in map(str.split, (folder / sums).read_text().splitlines())}
    built = {n for n in found if not n.startswith("SHA256SUMS") and not n.endswith(".update")}
    if set(noted) != built or any(found[n] != noted[n] for n in built):
        raise Problem("The packages are not the ones that were built and tested")
    return found


def notes(version, previous, beta, assets):
    tag = f"rift-v{version}"
    text = split((ROOT / "CHANGELOG.md").read_text(encoding="utf-8"))[1][0]
    if text[0] != heading(version):
        raise Problem("The changelog does not begin with this version")
    changed = re.sub(r"\]\((?![a-z]+:|#)([^)]+)\)", rf"]({WEB}/blob/{tag}/\1)", text[1])
    body = [
        f"## What changed in {version}\n\n{changed}",
        "> [!IMPORTANT]\n> **Already on 0.7.0 or later?** Rift installs this version by itself if automatic updates are "
        "on. It runs the next time you open Rift. You don't need the `.update` files.",
    ]
    if beta:
        body.append(
            "> [!WARNING]\n> **Public beta.** Back up your configuration and saves before upgrading. Windows builds are "
            "experimental and have not been tested on a physical PC for this release. The Windows installer and portable "
            "executable have no Authenticode signature, so Windows may show a warning. Rift verifies its own automatic "
            "updates separately.")
    body.append(
        f"[Installation and checksums]({WEB}/blob/{tag}/docs/INSTALL.md) · "
        f"[Update settings]({WEB}/blob/{tag}/docs/GUIDE.md#new-versions-of-rift) · "
        f"[Changes since {previous}]({WEB}/compare/rift-v{previous}...{tag})")
    return with_downloads("\n\n".join(body) + "\n", section(tag, assets))


def commit(version):
    """The commit for the tag. The same again when a release is tried again."""
    changed = run("git", "status", "--porcelain", "--untracked-files=no").split("\n")
    if sorted(line[3:] for line in changed if line) != STAMPED:
        raise Problem(f"Only {', '.join(STAMPED)} may differ from main")
    date = run("git", "show", "-s", "--format=%cI", "HEAD").strip()
    who = {f"GIT_{w}_{k}": v for w in ("AUTHOR", "COMMITTER") for k, v in zip(("NAME", "EMAIL"), BOT)}
    env = os.environ | who | {"GIT_AUTHOR_DATE": date, "GIT_COMMITTER_DATE": date}
    run("git", "commit", "-q", "-m", f"Rift v{version}", "--", *STAMPED, env=env)
    return run("git", "rev-parse", "HEAD").strip()


def same(release, files):
    """Whether GitHub has exactly these files, complete."""
    return {a["name"]: (a["state"], a["digest"]) for a in release["assets"]} \
        == {name: ("uploaded", f"sha256:{sha}") for name, sha in files.items()}


def website(release):
    """What the website offers once this is out, decided by the website's own code."""
    release = release | {"draft": False, "published_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    others = [r for r in releases() if r["id"] != release["id"]]
    print(run("node", ".github/scripts/website_offers.mjs", release["tag_name"], input=json.dumps([release, *others])))


def reachable(release):
    """Try every public address without an account, as Rift and the website do."""
    for asset in release["assets"]:
        address = f"{WEB}/releases/download/{release['tag_name']}/{asset['name']}"
        for attempt in range(6):
            try:
                with urllib.request.urlopen(urllib.request.Request(address, method="HEAD"), timeout=30) as answer:
                    if int(answer.headers["Content-Length"]) == asset["size"]:
                        break
            except OSError as problem:
                print(f"{asset['name']}: {problem}")
            time.sleep(5 * attempt)
        else:
            raise Problem(f"The release is out, but {address} does not answer")


def shown_as_latest(tag):
    """GitHub puts this one on the repository's first page."""
    for attempt in range(6):
        if api("releases/latest")["tag_name"] == tag:
            return
        time.sleep(5 * attempt)
    raise Problem(f"{tag} is out, but GitHub does not show it as the latest release")


def remove(release):
    run("gh", "api", "-X", "DELETE", f"repos/{REPOSITORY}/releases/{release['id']}")


def publish(version, folder, rehearsal):
    files = check_files(folder, version)
    beta = channel() == "beta"
    tag = f"rift-v{version}"
    existing = releases()
    previous = newest([r for r in existing if r["tag_name"] != tag])
    # Nothing but a release's own tag, so a rehearsal cannot be taken for one.
    label = f"rift-rehearsal-{os.environ['GITHUB_RUN_ID']}" if rehearsal else tag
    for other in (r for r in existing if r["tag_name"] == label):
        if not other["draft"]:
            if same(other, files):
                print(f"{tag} is out already, with these files.")
                return reachable(other)
            raise Problem(f"{tag} is out already, with other files. Choose a new version")
        if other["author"]["login"] != BOT[0]:
            raise Problem(f"There is a draft of {tag} that a person made. Publish or delete it first")
        remove(other)  # Left by an attempt that was interrupted.
    check_version(version, previous)

    # Never a pre-release for GitHub, which cannot make one the latest. The title
    # and the notes say when it is a beta. sign_updates.py relies on this.
    text = notes(version, previous, beta, set(files))
    sha = commit(version)
    print(text)
    draft = api("releases", "--input", "-", input=json.dumps({
        "tag_name": label, "target_commitish": "main", "draft": True, "prerelease": False, "body": text,
        "name": f"Rift v{version}" + (" — Public Beta" if beta else "") + (" (rehearsal)" if rehearsal else ""),
    }))
    try:
        # Only people who can write here see a draft, and nobody is told about it.
        run("gh", "release", "upload", label, *sorted(folder.iterdir()), "--repo", REPOSITORY)
        draft = api(f"releases/{draft['id']}")
        if not same(draft, files):
            raise Problem("GitHub did not receive every file as it was built")
        website(draft)
        if rehearsal:
            # As with a tag, but where nobody sees it.
            run("git", "push", "-q", "origin", f"{sha}:refs/rehearsal/{label}")
            run("git", "push", "-q", "origin", "--delete", f"refs/rehearsal/{label}")
            print("Everything is ready. A release would be published now.")
            return
        # Fails if the tag is there and points to anything else.
        run("git", "push", "-q", "origin", f"{sha}:refs/tags/{tag}")
        # From here on people get it: all files at once. Should the answer get
        # lost, it may be out, so it is not removed any more.
        ready, draft = draft, None
        final = api(f"releases/{ready['id']}", "-X", "PATCH", "-F", "draft=false", "-f", "make_latest=true")
    finally:
        if draft:
            remove(draft)
    if final["draft"] or final["tag_name"] != tag or not same(final, files):
        raise Problem(f"{tag} is not out as it should be. Look at {WEB}/releases")
    reachable(final)
    shown_as_latest(tag)
    print(f"Rift {version} is out: {final['html_url']}")
    output(url=final["html_url"])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("prepare", "publish"):
        command = commands.add_parser(name)
        command.add_argument("version", type=lambda v: v.strip().removeprefix("rift-").removeprefix("v"))
        command.add_argument("--rehearsal", action="store_true")
    commands.choices["prepare"].add_argument("--note", default="", help="a change that is not in the changelog")
    commands.choices["publish"].add_argument("folder", type=Path)
    commands.add_parser("record")
    a = parser.parse_args()
    try:
        if a.command == "prepare":
            prepare(a.version, a.note, a.rehearsal)
        elif a.command == "publish":
            publish(a.version, a.folder.resolve(), a.rehearsal)
        else:
            record()
    except Problem as problem:
        sys.exit(f"::error::{problem}" if os.environ.get("GITHUB_ACTIONS") else str(problem))


if __name__ == "__main__":
    main()
