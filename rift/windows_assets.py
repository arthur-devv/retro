"""Stage the Windows installer and a self-contained folder for ZIP extraction."""

import hashlib
import shutil
import sys
import tomllib
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile


def package(root, target):
    version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
    release = root / "target" / target / "release"
    output = root / "target" / "windows-assets" / version
    output.mkdir(parents=True, exist_ok=True)
    stem = f"Rift_{version}_x64"
    installer = output / f"{stem}-setup.exe"
    portable = output / f"{stem}-portable.zip"
    files = [
        release / "rift.exe",
        root.parent / "LICENSE",
        root.parent / "docs/THIRD-PARTY-NOTICES.md",
        root / "target/THIRD-PARTY-LICENCES.txt",
    ]
    loader = release / "WebView2Loader.dll"
    if target.endswith("-gnu") or loader.exists():
        files.append(loader)
    sums = output / "SHA256SUMS-windows"
    sums.unlink(missing_ok=True)
    shutil.copyfile(release / "bundle/nsis" / installer.name, installer)
    with ZipFile(portable, "w", ZIP_DEFLATED) as archive:
        for path in files:
            archive.write(path, f"portable/{path.name}")
    with ZipFile(portable) as archive:
        if archive.testzip() is not None:
            raise ValueError("Corrupt Windows ZIP")
    lines = []
    for path in (installer, portable):
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        lines.append(f"{digest}  {path.name}\n")
    sums.write_text("".join(lines), encoding="ascii", newline="\n")
    print(output)


if __name__ == "__main__":
    package(Path(__file__).resolve().parent, sys.argv[1])
