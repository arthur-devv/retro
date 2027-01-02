#!/bin/sh
# Make the AppImage from what package.sh built. Run it on Debian 12, which is
# old enough for its libraries to work on every supported distribution.
# Needs curl, file, squashfs-tools and the packages in packages.yml.
set -eu
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
libs=/usr/lib/x86_64-linux-gnu
cd target/package
app=$PWD/Rift.AppDir
# Without the version, because Rift updates the file in its place.
image=Rift-x86_64.AppImage
rm -rf "$app" "$image" tools
mkdir tools

fetch() { # address, SHA-256, file
  curl --proto '=https' -fsSL --retry 3 -o "tools/$3" "$1"
  echo "$2  tools/$3" | sha256sum -c --quiet
  chmod +x "tools/$3"
}
fetch https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage \
  c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d linuxdeploy
fetch https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
  2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d runtime

cp -r "rift-$version-linux-x86_64" "$app"
mkdir "$app/usr"
mv "$app/bin" "$app/share" "$app/usr"
usr=$app/usr

# What the libraries load by name, where rift/crates/core/src/appimage.rs says.
webkit=lib/x86_64-linux-gnu/webkit2gtk-4.1
mkdir -p "$usr/$webkit/injected-bundle" "$usr/lib/gdk-pixbuf" "$usr/lib/gtk" "$usr/lib/gio" \
  "$usr/lib/gstreamer" "$usr/share/glib-2.0/schemas"
cp "$libs"/webkit2gtk-4.1/WebKit*Process "$usr/$webkit/"
cp "$libs"/webkit2gtk-4.1/injected-bundle/*.so "$usr/$webkit/injected-bundle/"
cp "$libs"/gdk-pixbuf-2.0/2.10.0/loaders/libpixbufloader-svg.so "$usr/lib/gdk-pixbuf/"
cp "$libs"/gtk-3.0/3.0.0/immodules/im-wayland.so "$libs"/gtk-3.0/3.0.0/immodules/im-xim.so "$usr/lib/gtk/"
cp "$libs"/gio/modules/libdconfsettings.so "$usr/lib/gio/"
cp /usr/share/glib-2.0/schemas/org.gtk.Settings.*.xml /usr/share/glib-2.0/schemas/org.gnome.desktop.*.xml \
  "$usr/share/glib-2.0/schemas/"
glib-compile-schemas "$usr/share/glib-2.0/schemas"

set -- --deploy-deps-only "$usr/$webkit" --deploy-deps-only "$usr/$webkit/injected-bundle"
for folder in gdk-pixbuf gtk gio; do set -- "$@" --deploy-deps-only "$usr/lib/$folder"; done
# These talk to your compositor and graphics driver, so they must be yours.
APPIMAGE_EXTRACT_AND_RUN=1 tools/linuxdeploy --appdir "$app" --executable "$usr/bin/rift" \
  --desktop-file "$usr/share/applications/rift.desktop" \
  --icon-file "$usr/share/icons/hicolor/scalable/apps/rift.svg" \
  --exclude-library 'libwayland-client.so*' --exclude-library 'libwayland-server.so*' \
  --exclude-library 'libwayland-egl.so*' "$@"

# The lists name the modules from `usr`, where Rift runs.
(
  cd "$usr"
  "$libs/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders" "$PWD/lib/gdk-pixbuf/libpixbufloader-svg.so" |
    sed "s|$PWD/||" > lib/gdk-pixbuf/loaders.cache
  "$libs/libgtk-3-0/gtk-query-immodules-3.0" "$PWD"/lib/gtk/*.so | sed "s|$PWD/||" > lib/gtk/immodules.cache
  grep -q '^"lib/' lib/gdk-pixbuf/loaders.cache
  grep -q '^"lib/' lib/gtk/immodules.cache
)
# WebKit knows its helpers by a fixed path. This one is as long, and starts
# in the folder Rift runs from.
sed -i "s|$libs/webkit2gtk-4.1|././/$webkit|g" "$usr"/lib/libwebkit2gtk-4.1.so.0
grep -q "././/$webkit" "$usr"/lib/libwebkit2gtk-4.1.so.0
if grep -q "$libs/webkit2gtk-4.1" "$usr"/lib/libwebkit2gtk-4.1.so.0; then exit 1; fi

# The exact packages these libraries are from, whose source Debian keeps.
find "$usr/lib" -type f -name '*.so*' -printf '*/%f\n' | sort -u |
  xargs dpkg-query -S 2>/dev/null | sed 's/: .*//' | sort -u |
  xargs dpkg-query -W -f '${source:Package} ${source:Version} (${Package})\n' |
  sort -u > "$usr/share/doc/rift/BUNDLED-PACKAGES.txt"
test -s "$usr/share/doc/rift/BUNDLED-PACKAGES.txt"
cut -d '(' -f 2 "$usr/share/doc/rift/BUNDLED-PACKAGES.txt" | tr -d ')' | while read -r package; do
  mkdir -p "$usr/share/doc/$package"
  cp -L "/usr/share/doc/$package/copyright" "$usr/share/doc/$package/"
done

mksquashfs "$app" tools/files -root-owned -noappend -comp zstd -Xcompression-level 19 -quiet -no-progress
cat tools/runtime tools/files > "$image"
chmod +x "$image"
rm -rf "$app" tools
sha256sum rift-*.tar.gz "$image" > SHA256SUMS
echo "$PWD/$image"
