"""Make signed Rift update assets from the verified release files."""
import argparse
import hashlib
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parent
PUBLIC_KEY = ROOT / "crates/core/src/release/public-key.hex"
LIMIT = 128 * 1024 * 1024 - 64


def sign(key, version, channel, platform, program):
    if not 0 < len(program) <= LIMIT:
        raise ValueError("Invalid executable size")
    digest = hashlib.sha256(program).hexdigest()
    message = f"rift-update-v1\n{version}\n{channel}\n{platform}\n{digest}\n".encode()
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "message"
        path.write_bytes(message)
        signature = subprocess.check_output([
            "openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", path,
        ])
    if len(signature) != 64:
        raise ValueError("Expected an Ed25519 signature")
    return signature + program


def verify(public, version, channel, platform, asset):
    """Check a finished file the way Rift does before it installs one."""
    data = asset.read_bytes()
    digest = hashlib.sha256(data[64:]).hexdigest()
    with tempfile.TemporaryDirectory() as folder:
        message, signature, key = (Path(folder) / n for n in ("message", "signature", "key"))
        message.write_bytes(f"rift-update-v1\n{version}\n{channel}\n{platform}\n{digest}\n".encode())
        signature.write_bytes(data[:64])
        key.write_bytes(public)
        subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER", "-inkey", key,
                        "-in", message, "-sigfile", signature], check=True, stdout=subprocess.DEVNULL)


def package(folder, key, pinned=None):
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
    version = workspace["package"]["version"]
    # Rift expects "beta" here for what GitHub calls a pre-release and "stable"
    # for the rest. release.py publishes no pre-releases, betas included.
    channel = "stable"
    public = subprocess.check_output(["openssl", "pkey", "-in", key, "-pubout", "-outform", "DER"])
    if public != bytes.fromhex("302a300506032b6570032100" + (pinned or PUBLIC_KEY).read_text().strip()):
        raise ValueError("The key does not match Rift's pinned update key")
    stem = f"rift-{version}-linux-x86_64"
    with tarfile.open(folder / f"{stem}.tar.gz", "r:gz") as archive:
        member = archive.getmember(f"{stem}/bin/rift")
        if not member.isfile():
            raise ValueError("Expected a regular Linux executable")
        linux = archive.extractfile(member).read(LIMIT + 1)
    with (folder / "Rift-x86_64.AppImage").open("rb") as stream:
        image = stream.read(LIMIT + 1)
    with zipfile.ZipFile(folder / f"Rift_{version}_x64-portable.zip") as archive:
        with archive.open("portable/rift.exe") as stream:
            windows = stream.read(LIMIT + 1)
    if not linux.startswith(b"\x7fELF") or not windows.startswith(b"MZ") \
            or image[:4] != b"\x7fELF" or image[8:11] != b"AI\x02":
        raise ValueError("Unexpected program format")
    for platform, program in (("linux-x86_64", linux), ("linux-x86_64-appimage", image),
                              ("windows-x86_64", windows)):
        asset = folder / f"rift-{version}-{platform}.update"
        asset.write_bytes(sign(key, version, channel, platform, program))
        verify(public, version, channel, platform, asset)
        print(asset)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path, help="directory of verified release files")
    parser.add_argument("--key", type=Path, required=True, help="private Ed25519 PEM file")
    parser.add_argument("--public-key", type=Path, help="for rehearsals: the key to expect instead of Rift's")
    args = parser.parse_args()
    package(args.folder, args.key, args.public_key)
