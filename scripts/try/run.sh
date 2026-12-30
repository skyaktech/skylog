#!/usr/bin/env bash
# Runs in the container of scripts/try-linux.sh: installs what the checks need,
# then tries a download there. It leaves /try/picture.png.
#
# usage: run.sh FILE
set -euo pipefail

file="$1"
id=tech.skyak.skylog

fail() {
  echo "FAIL - $1" >&2
  exit 1
}
same() {
  [ "$(sha256sum <"$1")" = "$(sha256sum <"$2")" ]
}

. /etc/os-release

# What Skylog itself needs of each system, to run on a display of X11. A
# desktop has all of it. The driver here draws in software.
case "$ID" in
  ubuntu | debian) skylog_needs=(libvulkan1 mesa-vulkan-drivers) ;;
  fedora) skylog_needs=(vulkan-loader mesa-vulkan-drivers) ;;
  arch) skylog_needs=(vulkan-icd-loader vulkan-swrast) ;;
  *) fail "this script does not know the packages of $ID" ;;
esac

# What only the checks need: the display, and what looks at it. None of these
# may bring a font.
case "$ID" in
  ubuntu | debian)
    export DEBIAN_FRONTEND=noninteractive
    install=(apt-get install -y --no-install-recommends)
    checks_need=(desktop-file-utils python3 xdg-utils xdotool xvfb)
    apt-get update
    ;;
  fedora)
    install=(dnf install -y --setopt=install_weak_deps=False)
    checks_need=(desktop-file-utils python3 xdg-utils xdotool xorg-x11-server-Xvfb)
    ;;
  arch)
    install=(pacman -Syu --noconfirm)
    checks_need=(desktop-file-utils python xdg-utils xdotool xorg-server-xvfb)
    ;;
esac >/tmp/install.log 2>&1 || { cat /tmp/install.log >&2; fail "the lists of packages could not be read"; }
"${install[@]}" "${skylog_needs[@]}" "${checks_need[@]}" >/tmp/install.log 2>&1 || {
  cat /tmp/install.log >&2
  fail "the packages could not be installed"
}

for program in skylog cargo rustc; do
  ! command -v "$program" >/dev/null || fail "this system has $program"
done
fonts="$(find / -xdev -type f \( -name '*.[to]tf' -o -name '*.ttc' -o -name '*.pf[ab]' \
  -o -name '*.pcf*' -o -name '*.bdf*' -o -name '*.woff*' \))"
[ -z "$fonts" ] || fail "this system has fonts: $fonts"
echo "ok   - $PRETTY_NAME, without Skylog, Rust and fonts"

work="$(mktemp -d)"
cd "$work"
case "$file" in
  *.tar.gz)
    tree="$HOME/.local"
    mkdir -p "$tree"
    tar -xzf "$file" -C "$tree" --strip-components=1
    skylog=("$tree/bin/skylog")

    desktop-file-validate "$tree/share/applications/$id.desktop" || fail "the .desktop file is not valid"
    update-desktop-database "$tree/share/applications"
    default="$(xdg-mime query default text/x-log)"
    [ "$default" = "$id.desktop" ] || fail "a .log is opened with \"$default\", not $id.desktop"
    echo "ok   - the desktop opens a .log with Skylog"
    ;;
  *.AppImage)
    # A browser does not make a download a program.
    chmod +x "$file"
    "$file" --appimage-extract >/dev/null || fail "it does not unpack"
    root="$work/squashfs-root" tree="$work/squashfs-root/usr"
    # A container has no FUSE, which it needs otherwise.
    skylog=("$file" --appimage-extract-and-run)

    [ -d "$tree" ] || fail "it has no usr"
    [ "$(readlink "$root/AppRun")" = usr/bin/skylog ] || fail "AppRun is no link to usr/bin/skylog"
    # appimagetool adds the version to the entry at the top, and nothing else.
    told="$(grep '^X-AppImage-Version=' "$root/$id.desktop")" || fail "$id.desktop tells no version"
    [[ "$told" =~ ^X-AppImage-Version=[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$id.desktop tells \"$told\""
    grep -v '^X-AppImage-Version=' "$root/$id.desktop" | same /dev/stdin "$tree/share/applications/$id.desktop" ||
      fail "$id.desktop is another one"
    icon="$tree/share/icons/hicolor/256x256/apps/$id.png"
    same "$root/$id.png" "$icon" || fail "$id.png is another one"
    same "$root/.DirIcon" "$icon" || fail ".DirIcon is another one"
    echo "ok   - it has all that an AppImage needs"
    ;;
esac

help="$("${skylog[@]}" --help)" || fail "skylog --help fails"
[[ "$help" == "Usage: skylog "* ]] || fail "skylog --help prints no usage text: $help"
echo "ok   - skylog --help"

# All but those of glibc, as in scripts/make-linux.sh, come with Skylog.
libraries="$(ldd "$tree/bin/skylog")" || fail "ldd fails"
echo "$libraries"
own=0
while read -r library _ path _; do
  case "${library##*/}" in
    linux-vdso.so.1 | ld-linux* | libc.so.6 | libm.so.6 | libdl.so.2 | libpthread.so.0 | \
      librt.so.1 | libresolv.so.2 | libutil.so.1 | libgcc_s.so.1)
      [ "$path" != not ] || fail "$library is not found"
      ;;
    *)
      [ -f "$path" ] || fail "$library is not found"
      [[ "$(realpath "$path")" == "$(realpath "$tree")/lib/skylog/"* ]] || fail "$library is that of the system"
      own=$((own + 1))
      ;;
  esac
done <<<"$libraries"
[ "$own" -gt 0 ] || fail "it brings no library"
echo "ok   - it finds its $own libraries"

# The X server keeps what it shows in a file, as a picture of the kind XWD.
mkdir "$work/display"
Xvfb :1 -screen 0 1400x900x24 -nolisten tcp -fbdir "$work/display" >"$work/display.log" 2>&1 &
for _ in {1..100}; do
  [ ! -S /tmp/.X11-unix/X1 ] || break
  sleep 0.1
done
[ -S /tmp/.X11-unix/X1 ] || { cat "$work/display.log" >&2; fail "the display did not start"; }
export DISPLAY=:1
unset WAYLAND_DISPLAY

echo "hello from a log" >"$work/hello.log"
"${skylog[@]}" "$work/hello.log" >"$work/skylog.log" 2>&1 &
running=$!
window=''
for _ in {1..60}; do
  kill -0 "$running" 2>/dev/null || break
  # The title of the window with this class.
  window="$(xdotool search --onlyvisible --class '^tech\.skyak\.skylog$' getwindowname 2>/dev/null)" || window=''
  [ "$window" != hello.log ] || break
  sleep 0.5
done
sleep 3 # It may still be drawing.
python3 /try/picture.py "$work/display/Xvfb_screen0" /try/picture.png ||
  fail "no screenshot could be taken"
cat "$work/skylog.log"
kill -0 "$running" 2>/dev/null || fail "Skylog does not run"
[ "$window" = hello.log ] || fail "there is no window with the title hello.log and the class $id, but \"$window\""
echo "ok   - Skylog shows a log"
