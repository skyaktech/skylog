#!/usr/bin/env bash
# Makes the downloads for Linux of a version, such as 1.2.3, for the
# architecture it runs on: a .tar.gz and an AppImage. The last two lines on
# stdout are their full paths.
set -euo pipefail
unset CDPATH

usage() {
  cat >&2 <<'USAGE'
scripts/make-linux.sh VERSION [FOLDER]

  VERSION           three numbers, such as 1.2.3
  FOLDER            where the two files are made (default: target/linux)
  SKYLOG_BINARY     a built skylog to put into them, instead of building one
  APPIMAGE_RUNTIME  the runtime of the AppImage, a file
  appimagetool      in PATH

scripts/get-appimage-tools.sh gets the runtime and appimagetool.
USAGE
  exit 2
}
fail() {
  echo "make-linux.sh: $1" >&2
  exit 1
}

version="${1:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  echo "make-linux.sh: the version has to be three numbers, such as 1.2.3, not \"$version\"" >&2
  usage
}
[ $# -le 2 ] || usage
case "${2:-}" in
  -*) usage ;;
esac

root="$(cd "$(dirname "$0")/.." && pwd)"
folder="${2-$root/target/linux}"
id=tech.skyak.skylog
arch="$(uname -m)"
name="Skylog-$version-linux-$arch"

# Before the build, which takes minutes.
binary="${SKYLOG_BINARY:-}"
[ -z "$binary" ] || [ -f "$binary" ] || fail "no such file: $binary"
command -v appimagetool >/dev/null ||
  fail "appimagetool is not in PATH. Get it with scripts/get-appimage-tools.sh FOLDER, and put FOLDER into PATH."
runtime="${APPIMAGE_RUNTIME:-}"
[ -f "$runtime" ] ||
  fail "APPIMAGE_RUNTIME names no file: \"$runtime\". Get the runtime with scripts/get-appimage-tools.sh FOLDER, and set it to FOLDER/runtime."
need_dpkg_query() {
  command -v dpkg-query >/dev/null ||
    fail "there is no dpkg-query, which tells the licenses of the libraries. Run this on Ubuntu 24.04."
}
# What is built here always has libraries.
[ -n "$binary" ] || need_dpkg_query

if [ -z "$binary" ]; then
  # In the repository, for its rust-toolchain.toml. The folder of cargo's
  # output is given, as the environment may name another.
  # An rpath of the old kind also holds for what the libraries need themselves,
  # and comes before LD_LIBRARY_PATH.
  built="$(cd "$root" && cargo rustc --release --locked -p skylog --bin skylog \
    --target-dir "$root/target" --message-format json-render-diagnostics -- \
    -C 'link-arg=-Wl,--disable-new-dtags,-rpath,$ORIGIN/../lib/skylog')"
  # Cargo tells where it is: a target in its settings gets a folder of its own.
  # One of an earlier build may still be at the usual place.
  binary="$(sed -n 's/^{"reason":"compiler-artifact",.*"executable":"\([^"]*\)".*/\1/p' <<<"$built")"
  [ -f "$binary" ] || fail "cargo did not build one skylog, but: ${binary:-none}"
fi

# The files get to their place only when both are complete. Those of before
# would look like the result if this fails.
umask 022
mkdir -p -- "$folder"
folder="$(cd -- "$folder" && pwd)"
rm -f "$folder/$name.tar.gz" "$folder/$name.AppImage"
work="$(mktemp -d "$folder/.make-linux.XXXXXX")"
trap 'rm -rf "${work:?}"' EXIT
tree="$work/$name"

# The libraries that the binary needs to start, but for those that every Linux
# has. A new one that comes along is a decision, with a look at its license.
needed="$(ldd "$binary")" || fail "ldd cannot tell the libraries of $binary"
libraries=()
while read -r library arrow path _; do
  library="${library##*/}"
  case "$library" in
    linux-vdso.so.1 | ld-linux* | libc.so.6 | libm.so.6 | libdl.so.2 | libpthread.so.0 | \
      librt.so.1 | libresolv.so.2 | libutil.so.1 | libgcc_s.so.1) ;;
    libxcb.so.1 | libxcb-xkb.so.1 | libxkbcommon.so.0 | libxkbcommon-x11.so.0 | \
      libXau.so.6 | libXdmcp.so.6 | libbsd.so.0 | libmd.so.0)
      [ "$arrow" = '=>' ] && [ -f "$path" ] || fail "$library is not on this system: $binary needs it"
      libraries+=("$path")
      ;;
    *.so*) fail "$binary needs $library, which is not on the list of the libraries that come along" ;;
  esac
done <<<"$needed"

install -D -m 755 "$binary" "$tree/bin/skylog"
strip "$tree/bin/skylog"
add() {
  install -D -m 644 "$1" "$tree/$2"
}
add "$root/assets/linux/$id.desktop" "share/applications/$id.desktop"
for size in 32 48 64 128 256 512; do
  add "$root/assets/linux/icon-$size.png" "share/icons/hicolor/${size}x$size/apps/$id.png"
done
licenses=share/licenses/skylog
add "$root/LICENSE" "$licenses/LICENSE"
add "$root/THIRD-PARTY-LICENSES.txt" "$licenses/THIRD-PARTY-LICENSES.txt"
add "$root/assets/fonts/LICENSE" "$licenses/FONTS-LICENSE.txt"

if [ ${#libraries[@]} -gt 0 ]; then
  need_dpkg_query
  for path in "${libraries[@]}"; do
    # The file itself, as the libraries are links.
    file="$(realpath "$path")"
    add "$file" "lib/skylog/${path##*/}"
    # Some packages have their files in /lib, which is a link to /usr/lib.
    owner="$(dpkg-query -S "$file" 2>/dev/null || dpkg-query -S "${file#/usr}")" ||
      fail "no package has $file, so its license is not known"
    package="${owner%%:*}"
    add "/usr/share/doc/$package/copyright" "$licenses/libraries/$package"
  done
fi

tar -C "$work" --sort=name --owner=root:0 --group=root:0 --mode=a-s -czf "$work/$name.tar.gz" "$name"

mkdir "$work/AppDir"
mv "$tree" "$work/AppDir/usr"
ln -s usr/bin/skylog "$work/AppDir/AppRun"
cp "$root/assets/linux/$id.desktop" "$work/AppDir/$id.desktop"
cp "$root/assets/linux/icon-256.png" "$work/AppDir/$id.png"
cp "$root/assets/linux/icon-256.png" "$work/AppDir/.DirIcon"
# The tool is an AppImage itself. Unpacked first, it needs no FUSE. It writes
# VERSION into the entry of the AppDir, as X-AppImage-Version. Without it, it
# takes what the environment has, or a commit of git.
ARCH="$arch" VERSION="$version" APPIMAGE_EXTRACT_AND_RUN=1 appimagetool --runtime-file "$runtime" \
  "$work/AppDir" "$work/$name.AppImage" >&2 && [ -f "$work/$name.AppImage" ] ||
  fail "appimagetool made no AppImage. It says why above."
chmod 755 "$work/$name.AppImage"

mv "$work/$name.tar.gz" "$work/$name.AppImage" "$folder/"
echo "$folder/$name.tar.gz"
echo "$folder/$name.AppImage"
