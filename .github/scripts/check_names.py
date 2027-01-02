#!/usr/bin/env python3
"""File names that work on Linux and break on Windows or macOS.

Windows ignores case, so `home.ts` and `Home.tsx` are one module there: an
import of `./Home` finds either. That stopped the release of Rift 0.9.0.
"""

import re
import subprocess
import sys
from pathlib import PurePosixPath

# An import leaves these out.
MODULE = re.compile(r"(\.d)?\.[cm]?[jt]sx?$", re.I)
RESERVED = re.compile(r"(con|prn|aux|nul|com[1-9]|lpt[1-9])(\..*)?$", re.I)


def problems(files):
    found = []
    # Every folder counts too: `UI/a` and `ui/b` are in one folder on Windows.
    paths = {str(p) for f in files for p in (PurePosixPath(f), *PurePosixPath(f).parents) if p.name}
    seen = {}
    for path in sorted(paths):
        other = seen.setdefault(path.casefold(), path)
        if other != path:
            found.append(f"{path} and {other} are the same on Windows")
        name = PurePosixPath(path).name
        if RESERVED.match(name) or re.search(r'[<>:"\\|?*\x00-\x1f]|[ .]$', name):
            found.append(f"{path}: Windows does not allow this name")
    modules = {}
    for path in sorted(files):
        # Only source folders: package.json and the like are not imported.
        if "src" in PurePosixPath(path).parts and MODULE.search(path):
            stem = MODULE.sub("", path)
            other = modules.setdefault(stem.casefold(), path)
            # project.json and project.ts are told apart by the import's ending.
            if other != path and not {".json"} & {PurePosixPath(p).suffix for p in (path, other)}:
                found.append(f"{path} and {other} are the same module on Windows")
    return found


if __name__ == "__main__":
    listed = subprocess.check_output(["git", "ls-files", "-z"], text=True).split("\0")[:-1]
    result = problems(listed)
    print("\n".join(result) or f"{len(listed)} names are fine on every system.")
    sys.exit(bool(result))
