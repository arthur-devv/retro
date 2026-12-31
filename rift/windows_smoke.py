"""Exercise release binaries only on a disposable Windows Actions runner."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from zipfile import ZipFile


def run(*args):
    subprocess.run(args, check=True, timeout=120)


def check_app(exe, config):
    print(f"Checking {exe}", flush=True)
    header = exe.read_bytes()[:4096]
    pe = int.from_bytes(header[0x3C:0x40], "little")
    if int.from_bytes(header[pe + 92:pe + 94], "little") != 2:
        raise RuntimeError("Rift is not a windowed program and would open a terminal")
    version = subprocess.run([exe, "--version"], check=True, timeout=120, capture_output=True, text=True)
    if not version.stdout.startswith("rift "):
        raise RuntimeError("Rift does not print to a redirected output")
    run(exe, "--config", config, "--check")
    # WebView2 debugging is scoped to this process on the isolated runner.
    env = dict(os.environ, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9222",
               WEBVIEW2_USER_DATA_FOLDER=str(exe.parent / "webview-test"))
    app = subprocess.Popen([exe, "--config", config], env=env)
    try:
        run("node", Path(__file__).with_name("windows_webview.mjs"))
        run("pwsh", "-NoProfile", "-Command",
            f"if (!(Get-Process -Id {app.pid}).CloseMainWindow()) {{ exit 1 }}")
        if app.wait(timeout=30) != 0:
            raise RuntimeError("Rift did not close cleanly")
    finally:
        if app.poll() is None:
            app.kill()
            app.wait()


def smoke(assets, work):
    (sums,) = assets.rglob("SHA256SUMS-windows")
    (installer,) = sums.parent.glob("*-setup.exe")
    (portable,) = sums.parent.glob("*-portable.zip")
    expected = sums.read_text().splitlines()
    for path in (installer, portable):
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        if f"{digest}  {path.name}" not in expected:
            raise ValueError(f"Checksum mismatch for {path}")
    with ZipFile(portable) as archive:
        archive.extractall(work)
    roms = work / "Game Files"
    roms.mkdir()
    game = roms / "Rift Sample.nes"
    game.write_bytes(b"synthetic fixture")
    marker = work / "received.txt"
    marker.touch()  # --check rejects arguments naming paths that do not exist.
    player = work / "player.py"
    player.write_text("from pathlib import Path\nimport sys\n"
                      "assert len(sys.argv) == 3\n"
                      "Path(sys.argv[1]).write_bytes(Path(sys.argv[2]).read_bytes())\n")
    config = work / "library.json"
    config.write_text(json.dumps({"systems": [{
        "id": "nes", "name": "NES", "directory": str(roms), "extensions": ["nes"],
        "emulator": {"program": sys.executable, "arguments": [str(player), str(marker), "{file.path}"]},
    }]}))
    exe = work / "portable/rift.exe"
    check_app(exe, config)
    run(exe, "--config", config, "--launch", "Rift Sample")
    if marker.read_bytes() != game.read_bytes():
        raise RuntimeError("The emulator fixture received the wrong game")
    print("Portable startup, scan and fixture launch passed", flush=True)

    installed = work / "installed"
    # NSIS requires /D to be last and unquoted, including paths with spaces.
    subprocess.run(f'"{installer}" /S /D={installed}', timeout=180, check=True)
    check_app(installed / "rift.exe", config)
    run(installed / "uninstall.exe", "/S")
    for _ in range(60):
        if not (installed / "rift.exe").exists():
            break
        time.sleep(1)
    if (installed / "rift.exe").exists() or game.read_bytes() != b"synthetic fixture":
        raise RuntimeError("Uninstall did not remove Rift cleanly or modified the ROM")
    print("Installation, startup, scan and removal passed")


if __name__ == "__main__":
    if sys.platform != "win32" or os.getenv("RIFT_RUNNER") != "github-hosted":
        sys.exit("Requires a disposable GitHub-hosted Windows runner")
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        smoke(Path(sys.argv[1]).resolve(), Path(folder))
