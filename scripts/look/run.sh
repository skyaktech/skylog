#!/usr/bin/env bash
# Runs in the container of scripts/look-linux.sh: builds skylog, starts a
# display and skylog on it, and gives skylog the commands of stdin, but for
# `screenshot`, which the driver cannot do in a window on Linux.
#
# usage: run.sh wayland|x11 RUST [ARGUMENTS OF SKYLOG]
set -euo pipefail

display="$1" rust="$2"
shift 2
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
work="$(mktemp -d)"
export XDG_CACHE_HOME="$work/cache" XDG_RUNTIME_DIR="$work/runtime"
mkdir -m 700 "$XDG_RUNTIME_DIR"

# The one of the image, without the tools that rust-toolchain.toml adds.
built="$(RUSTUP_TOOLCHAIN="$rust" CARGO_HOME="$root/target/look/cargo" \
  cargo build --locked --manifest-path "$root/Cargo.toml" -p skylog --features driver \
  --target-dir "$root/target/look" --message-format json-render-diagnostics)"
# Cargo tells where it is: a target in its settings gets a folder of its own.
binary="$(sed -n 's/^{"reason":"compiler-artifact",.*"executable":"\([^"]*\)".*/\1/p' <<<"$built")"
[ -f "$binary" ] || {
  echo "run.sh: cargo did not build one skylog, but: ${binary:-none}" >&2
  exit 1
}

# Waits until a socket is there.
wait_for() {
  for _ in {1..100}; do
    [ ! -S "$1" ] || return 0
    sleep 0.1
  done
  echo "run.sh: the display did not start:" >&2
  cat "$work/display.log" >&2
  exit 1
}

unset DISPLAY WAYLAND_DISPLAY
Xvfb :1 -screen 0 1400x900x24 -nolisten tcp >"$work/display.log" 2>&1 &
wait_for /tmp/.X11-unix/X1
if [ "$display" = wayland ]; then
  # In the X server, as weston has no keyboard and mouse without one, and gpui
  # does not start then.
  printf '[shell]\npanel-position=none\nlocking=false\n' >"$work/weston.ini"
  DISPLAY=:1 weston --config="$work/weston.ini" --backend=x11 --renderer=pixman \
    --width=1400 --height=900 --idle-time=0 --socket=look >>"$work/display.log" 2>&1 &
  wait_for "$XDG_RUNTIME_DIR/look"
  export WAYLAND_DISPLAY=look
else
  export DISPLAY=:1
fi

take_picture() {
  DISPLAY=:1 import -window root "$work/picture.png" >&2 &&
    mv "$work/picture.png" /pictures/picture.png
}

mkfifo "$work/commands" "$work/replies"
GPUI_KIT_DRIVER=stdin "$binary" "$@" \
  <"$work/commands" >"$work/replies" &
skylog=$!
exec 3>"$work/commands" 4<"$work/replies"

failed=''
trap '' PIPE
while IFS= read -r line; do
  if [ "$line" = screenshot ]; then
    # What was done before is on the display then.
    printf 'frame 2\n' >&3 && IFS= read -r reply <&4 || break
    sleep 0.3
    case "$reply" in
      '{"ok":true'*)
        if take_picture; then
          reply='{"ok":true}'
        else
          reply='{"ok":false,"error":"no picture could be taken"}' failed=yes
        fi
        ;;
    esac
  else
    printf '%s\n' "$line" >&3 && IFS= read -r reply <&4 || break
  fi
  printf '%s\n' "$reply"
done
exec 3>&-
cat <&4
code=0
wait "$skylog" || code=$?
[ "$code" -ne 0 ] || [ -z "$failed" ] || code=1
exit "$code"
