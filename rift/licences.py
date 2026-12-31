#!/usr/bin/env python3
"""Print the licences of everything compiled into Rift."""

import json
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
NAMES = ("licen", "copying", "notice", "copyright", "unlicense")


def texts(folder):
    found = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(NAMES)]
    return [f.read_text(encoding="utf-8", errors="replace").strip() for f in found]


TARGET = sys.argv[1] if len(sys.argv) > 1 else "x86_64-unknown-linux-gnu"


def crates():
    command = ["cargo", "metadata", "--locked", "--format-version=1", f"--filter-platform={TARGET}"]
    data = json.loads(subprocess.check_output(command, cwd=HERE))
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    todo, seen = list(data["workspace_members"]), set()
    while todo:
        at = todo.pop()
        if at in seen:
            continue
        seen.add(at)
        # Only what ends up in the program, not what builds or tests it.
        todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    # It only builds OpenSSL, but the OpenSSL it builds is in the program.
    seen |= {i for i in packages if packages[i]["name"] == "openssl-src"}
    for package in (packages[i] for i in seen if packages[i]["source"]):
        folder = pathlib.Path(package["manifest_path"]).parent
        if package["name"] == "sdl2-sys" and "windows" in TARGET:
            yield "SDL 2", "bundled", "Zlib", "https://libsdl.org", texts(folder / "SDL")
        if package["name"] == "openssl-src":
            folder /= "openssl"
        yield package["name"], package["version"], package["license"] or "", package["repository"] or "", texts(folder)


def modules():
    lock = json.loads((HERE / "ui/package-lock.json").read_text())["packages"]
    for path, entry in lock.items():
        # The style sheet is Tailwind's, although it only builds.
        if path and (not entry.get("dev") or path == "node_modules/tailwindcss"):
            folder = HERE / "ui" / path
            package = json.loads((folder / "package.json").read_text())
            yield package["name"], package["version"], package.get("license", ""), package.get("homepage", ""), texts(folder)


groups, without = {}, []
for name, version, licence, home, found in sorted([*crates(), *modules()]):
    line = f"{name} {version} ({licence}) {home}".strip()
    if not found:
        without.append(line)
    for text in found:
        groups.setdefault(text, []).append(line)

out = ["Rift contains the packages below. Each keeps its own licence."]
if without:
    out.append("These packages name a licence but include no text of it:\n\n" + "\n".join(without))
out += ["\n".join(lines) + "\n\n" + text for text, lines in groups.items()]
report = ("\n\n" + "=" * 78 + "\n\n").join(out) + "\n"
if len(sys.argv) > 2:
    pathlib.Path(sys.argv[2]).write_text(report, encoding="utf-8")
else:
    sys.stdout.write(report)
