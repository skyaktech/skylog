#!/usr/bin/env bash
# Makes Skylog.app, signed ad hoc: it runs on the Mac that made it.
# The last line on stdout is the full path of the bundle.
set -euo pipefail
unset CDPATH

usage() {
  cat >&2 <<'USAGE'
scripts/make-app.sh [FOLDER]

  FOLDER          where Skylog.app is made (default: target/app)
  SKYLOG_BINARY   a built skylog to put into it, instead of building one
USAGE
  exit 2
}
[ $# -le 1 ] || usage
case "${1:-}" in
  -*) usage ;;
esac

root="$(cd "$(dirname "$0")/.." && pwd)"
folder="${1-$root/target/app}"

if [ -n "${SKYLOG_BINARY:-}" ]; then
  binary="$SKYLOG_BINARY"
else
  # In the repository, for its rust-toolchain.toml. The folder of cargo's
  # output is given, as the environment may name another.
  built="$(cd "$root" && cargo build --release --locked -p skylog --target-dir "$root/target" \
    --message-format json-render-diagnostics)"
  # Cargo tells where it is: a target in its settings gets a folder of its own.
  # One of an earlier build may still be at the usual place.
  binary="$(sed -n 's/^{"reason":"compiler-artifact",.*"executable":"\([^"]*\)".*/\1/p' <<<"$built")"
  [ -f "$binary" ] || {
    echo "make-app.sh: cargo did not build one skylog, but: ${binary:-none}" >&2
    exit 1
  }
fi
[ -f "$binary" ] || {
  echo "make-app.sh: no such file: $binary" >&2
  exit 1
}

# The version of the workspace.
version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml")"
[ -n "$version" ] || {
  echo "make-app.sh: no version in $root/Cargo.toml" >&2
  exit 1
}

# Made beside the bundle, which is replaced only by a complete one.
mkdir -p -- "$folder"
folder="$(cd -- "$folder" && pwd)"
work="$(mktemp -d "$folder/.make-app.XXXXXX")"
trap 'rm -rf "$work"' EXIT
contents="$work/Skylog.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources" "$work/icon"

cp -X "$binary" "$contents/MacOS/skylog"
chmod 755 "$contents/MacOS/skylog"
strip -x "$contents/MacOS/skylog"

cp -X "$root/assets/Info.plist" "$contents/Info.plist"
for key in CFBundleShortVersionString CFBundleVersion; do
  plutil -replace "$key" -string "$version" "$contents/Info.plist"
done

# Assets.car is for macOS 26 and newer, Skylog.icns for older ones.
# actool leaves a process behind for some minutes. It must not get files that
# the caller has open: who reads a pipe to its end would wait for that process.
(
  for fd in /dev/fd/*; do
    fd="${fd##*/}"
    # 255 is the script itself, which bash does not hand on.
    if [ "$fd" -gt 2 ] && [ "$fd" -ne 255 ]; then eval "exec $fd>&-"; fi
  done
  exec xcrun actool "$root/assets/Skylog.icon" --compile "$work/icon" \
    --app-icon Skylog --platform macosx --minimum-deployment-target 14.0 \
    --output-partial-info-plist "$work/icon.plist"
) </dev/null >"$work/actool.log" 2>&1 || {
  cat "$work/actool.log" >&2
  exit 1
}
for name in Assets.car Skylog.icns; do
  [ -f "$work/icon/$name" ] || {
    cat "$work/actool.log" >&2
    echo "make-app.sh: actool made no $name" >&2
    exit 1
  }
  cp -X "$work/icon/$name" "$contents/Resources/$name"
done

cp -X "$root/LICENSE" "$root/THIRD-PARTY-LICENSES.txt" "$contents/Resources/"

codesign --force --sign - "$work/Skylog.app"

rm -rf "$folder/Skylog.app"
mv "$work/Skylog.app" "$folder/Skylog.app"
echo "$folder/Skylog.app"
