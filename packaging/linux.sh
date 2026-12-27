#!/bin/sh
# Makes one file that runs on most Linux systems.
# packaging/linux.sh <folder with the programs> <output file>
# Needs appimagetool in the PATH, or its place in $APPIMAGETOOL.
set -eu
bin=$1
out=$2
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/usr/bin"
cp "$bin/voxshift-app" "$bin/voxshift" "$dir/usr/bin/"
cp "$here/voxshift.desktop" "$dir/"
cp "$here/../assets/icon.png" "$dir/voxshift.png"
cat > "$dir/AppRun" <<'RUN'
#!/bin/sh
exec "$(dirname "$(readlink -f "$0")")/usr/bin/voxshift-app" "$@"
RUN
chmod 755 "$dir/AppRun" "$dir/usr/bin/"*
chmod -R a+rX "$dir"
ARCH=x86_64 "${APPIMAGETOOL:-appimagetool}" --appimage-extract-and-run "$dir" "$out"
