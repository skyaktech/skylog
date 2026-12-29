#!/usr/bin/env bash
# Looks at the window of skylog on Linux, on a machine without a screen. What
# runs in the container is scripts/look/run.sh.
set -euo pipefail
unset CDPATH

usage() {
  cat >&2 <<'END'
scripts/look-linux.sh [--display wayland|x11] [--no-fonts] [--home DIR] [--] [ARGUMENTS OF SKYLOG]

  Starts skylog in a container, with a display that no screen shows, and
  gives it the lines of stdin as commands of the driver. Needs Docker.

  --display   wayland (as without it): a compositor that draws no title bar.
              x11: an X server, where skylog gets none of its own.
  --no-fonts  skylog finds no font of the system.
  --home DIR  the home of skylog, kept in DIR on the host.

  screenshot FILE.png   writes what the display shows to FILE.png on the host.

A file that skylog is to open has to be under the repository.
END
}

wrong_use() {
  echo "look-linux.sh: $1" >&2
  usage
  exit 2
}

fail() {
  echo "look-linux.sh: $1" >&2
  exit 1
}

display=wayland home='' no_fonts=()
while [ $# -gt 0 ]; do
  case "$1" in
    --display)
      display="${2:-}"
      case "$display" in
        wayland | x11) ;;
        *) wrong_use "--display takes wayland or x11, not '$display'" ;;
      esac
      shift 2
      ;;
    --home)
      home="${2:-}"
      [ -n "$home" ] || wrong_use "--home takes a folder"
      shift 2
      ;;
    --no-fonts)
      no_fonts=(--tmpfs /usr/share/fonts --tmpfs /usr/local/share/fonts)
      shift
      ;;
    --)
      shift
      break
      ;;
    -*) wrong_use "unknown option $1" ;;
    *) break ;;
  esac
done

command -v docker >/dev/null || fail "this needs docker, and there is none in PATH."

here="$PWD"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/look-linux.XXXXXX")"
container="skylog-look-$$"
started=''
clean_up() {
  [ -z "$started" ] || docker rm -f "$container" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap clean_up EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# Without --home a run has one of its own, which goes with it.
home="${home:-$work/home}"
mkdir -p "$home" "$work/pictures" "$root/target/look"
home="$(cd "$home" && pwd)"

# A new Dockerfile or a new Rust makes a new image.
rust="$(sed -n 's/^channel = "\(.*\)"$/\1/p' "$root/rust-toolchain.toml")"
image="skylog-look:$rust-$(cksum <"$root/scripts/look/Dockerfile" | tr ' ' -)"
docker image inspect "$image" >/dev/null 2>&1 ||
  docker build --build-arg "RUST=$rust" -t "$image" "$root/scripts/look" >&2 ||
  fail "docker build failed."

# Paths of files mean the same in the container.
case "$here/" in
  "$root"/*) ;;
  *) here="$root" ;;
esac
mkfifo "$work/commands" "$work/replies"
started=yes
docker run --rm -i --init --name "$container" --user "$(id -u):$(id -g)" \
  -v "$root:$root:ro" -v "$root/target/look:$root/target/look" \
  -v "$home:/home/look" -v "$work/pictures:/pictures" \
  ${no_fonts[@]+"${no_fonts[@]}"} -e HOME=/home/look -w "$here" \
  "$image" "$root/scripts/look/run.sh" "$display" "$rust" "$@" \
  <"$work/commands" >"$work/replies" &
exec 3>"$work/commands" 4<"$work/replies"

failed=''
# If skylog ends early, there is nobody to write to.
trap '' PIPE
while IFS= read -r line || [ -n "$line" ]; do
  read -r command file <<<"$line" || true
  # The driver has no reply to these.
  case "$command" in '' | '#'*) continue ;; esac
  if [ "$command" = screenshot ]; then
    # Quoted, as the driver takes it.
    case "$file" in \"*\" | \'*\') file="${file:1:${#file}-2}" ;; esac
    case "$file" in
      *.png) ;;
      *)
        echo "look-linux.sh: screenshot takes a FILE.png, not '$file'" >&2
        failed=yes
        continue
        ;;
    esac
    line=screenshot
  fi
  printf '%s\n' "$line" 2>/dev/null >&3 || break
  IFS= read -r reply <&4 || break
  if [ "$command" = screenshot ] && [ -f "$work/pictures/picture.png" ]; then
    mkdir -p "$(dirname -- "$file")" && mv -f "$work/pictures/picture.png" "$file" || failed=yes
  fi
  printf '%s\n' "$reply"
  [ "$command" != quit ] || break
done
exec 3>&-
# What skylog prints otherwise, as for --help.
cat <&4
code=0
wait $! || code=$?
[ "$code" -ne 0 ] || [ -z "$failed" ] || code=1
exit "$code"
