#!/bin/sh
# Makes the Mac app for Intel and Apple chips, as a disk image and as an update file.
# packaging/macos.sh <version> <Apple build folder> <Intel build folder> <output folder>
set -eu
version=$1
arm=$2
intel=$3
out=$4
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
app="$dir/Voxshift.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$out"
for f in voxshift-app voxshift; do
  lipo -create "$arm/$f" "$intel/$f" -output "$app/Contents/MacOS/$f"
  chmod 755 "$app/Contents/MacOS/$f"
done
cp "$here/../assets/icon.icns" "$app/Contents/Resources/icon.icns"
sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
# Without a paid Apple account this is only a local signature. Apple chips need at least that.
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
tar -czf "$out/Voxshift-macOS.tar.gz" -C "$dir" Voxshift.app
ln -s /Applications "$dir/Applications"
hdiutil create -volname Voxshift -srcfolder "$dir" -ov -format UDZO "$out/Voxshift-macOS.dmg"
