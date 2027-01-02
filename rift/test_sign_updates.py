"""Exercise the release tool without the maintainer's signing key."""
import hashlib
import io
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import sign_updates


class Signing(unittest.TestCase):
    def test_every_package(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            key = folder / "test.pem"
            public = folder / "test.pub"
            pinned = folder / "test.hex"
            subprocess.run(["openssl", "genpkey", "-algorithm", "Ed25519", "-out", key], check=True)
            subprocess.run(["openssl", "pkey", "-in", key, "-pubout", "-out", public], check=True)
            der = subprocess.check_output(["openssl", "pkey", "-in", key, "-pubout", "-outform", "DER"])
            pinned.write_text(der[-32:].hex())
            (folder / "Cargo.toml").write_text(
                '[workspace.package]\nversion = "1.2.3"\n[workspace.metadata.release]\nchannel = "beta"\n'
            )
            linux, windows, image = b"\x7fELFdemo", b"MZdemo", b"\x7fELF\2\1\1\0AI\2demo"
            stem = "rift-1.2.3-linux-x86_64"
            with tarfile.open(folder / f"{stem}.tar.gz", "w:gz") as archive:
                member = tarfile.TarInfo(f"{stem}/bin/rift")
                member.size = len(linux)
                archive.addfile(member, io.BytesIO(linux))
            with zipfile.ZipFile(folder / "Rift_1.2.3_x64-portable.zip", "w") as archive:
                archive.writestr("portable/rift.exe", windows)
            (folder / "Rift-x86_64.AppImage").write_bytes(image)
            with self.assertRaisesRegex(ValueError, "pinned"):
                sign_updates.package(folder, key)
            with patch.object(sign_updates, "ROOT", folder):
                sign_updates.package(folder, key, pinned)
            asset = folder / "damaged"
            asset.write_bytes((folder / "rift-1.2.3-linux-x86_64.update").read_bytes() + b"!")
            with self.assertRaises(subprocess.CalledProcessError):
                sign_updates.verify(der, "1.2.3", "stable", "linux-x86_64", asset)
            for os, expected in (("linux-x86_64", linux), ("linux-x86_64-appimage", image), ("windows-x86_64", windows)):
                data = (folder / f"rift-1.2.3-{os}.update").read_bytes()
                self.assertEqual(data[64:], expected)
                (folder / "sig").write_bytes(data[:64])
                digest = hashlib.sha256(expected).hexdigest()
                (folder / "msg").write_bytes(f"rift-update-v1\n1.2.3\nstable\n{os}\n{digest}\n".encode())
                subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey", public,
                                "-in", folder / "msg", "-sigfile", folder / "sig"], check=True)


if __name__ == "__main__":
    unittest.main()
