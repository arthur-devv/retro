#!/usr/bin/env python3
"""Relative links and headings in the documentation, and the files CMake installs."""

import os
import re
import subprocess
import sys


def slug(heading):
    text = re.sub(r"[^\w\- ]", "", re.sub(r"[`*]", "", heading).strip().lower())
    return text.replace(" ", "-")


files = subprocess.check_output(["git", "ls-files", "*.md"], text=True).splitlines()
text = {f: open(f, encoding="utf-8").read() for f in files}
headings = {f: {slug(h) for h in re.findall(r"^#+ (.*)", t, re.M)} for f, t in text.items()}
problems = []
for file, body in text.items():
    for link in re.findall(r'(?:\]\(|(?:src|href)=")([^)"\s]+)', body):
        if re.match(r"[a-z]+:", link):
            continue
        path, _, anchor = link.partition("#")
        target = os.path.normpath(os.path.join(os.path.dirname(file), path)) if path else file
        if not os.path.exists(target):
            problems.append(f"{file}: no such file: {link}")
        elif anchor and target in headings and anchor not in headings[target]:
            problems.append(f"{file}: no such heading: {link}")

for path in re.findall(r"(?<![\w/$}])(?:docs|examples|desktop|rift)/[\w./-]+\.\w+", open("CMakeLists.txt").read()):
    if not os.path.exists(path):
        problems.append(f"CMakeLists.txt: no such file: {path}")

print("\n".join(problems) or f"{len(files)} documents are fine.")
sys.exit(bool(problems))
