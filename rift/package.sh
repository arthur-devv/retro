#!/bin/sh
# Build the archive that is published. Run `npm --prefix rift/ui ci` first.
set -eu
cd "$(dirname "$0")"
# Made-up ratings are for working on the design only.
unset VITE_SAMPLES
npm --prefix ui run build
cargo build --locked --release -p rift --features custom-protocol,self-update

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
name="rift-$version-linux-x86_64"
out=target/package
rm -rf "$out"
mkdir -p "$out/$name/bin" "$out/$name/share/applications" \
  "$out/$name/share/icons/hicolor/scalable/apps" "$out/$name/share/doc/rift/examples"
cd "$out/$name"
cp ../../release/rift bin/
cp ../../../desktop/rift.desktop share/applications/
cp ../../../ui/public/logo.svg share/icons/hicolor/scalable/apps/rift.svg
cp -r ../../../../examples/sample share/doc/rift/examples/
cp ../../../../LICENSE ../../../../CHANGELOG.md share/doc/rift/
cp ../../../../docs/THIRD-PARTY-NOTICES.md share/doc/rift/
python3 ../../../licences.py > share/doc/rift/THIRD-PARTY-LICENCES.txt
cd ..
tar --sort=name --owner=0 --group=0 --numeric-owner -czf "$name.tar.gz" "$name"
sha256sum "$name.tar.gz" > SHA256SUMS
echo "$PWD/$name.tar.gz"
