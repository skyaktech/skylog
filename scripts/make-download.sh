#!/usr/bin/env bash
# Makes the download of a version, such as 1.2.3: Skylog-1.2.3.zip, and beside
# it the app that is in it. The last line on stdout is the full path of the zip.
set -euo pipefail
unset CDPATH

usage() {
  cat >&2 <<'USAGE'
scripts/make-download.sh VERSION [FOLDER]

  VERSION         three numbers, such as 1.2.3
  FOLDER          where Skylog.app and Skylog-VERSION.zip are made (default: target/download)
  SKYLOG_BINARY   as for scripts/make-app.sh
  SIGN_AS         the name of a certificate: sign with it, and let Apple check the download
  NOTARY_PROFILE  the keychain profile with the password for Apple (default: skyed)
USAGE
  exit 2
}
version="${1:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  echo "make-download.sh: the version has to be three numbers, such as 1.2.3, not \"$version\"" >&2
  usage
}
[ $# -le 2 ] || usage
case "${2:-}" in
  -*) usage ;;
esac

root="$(cd "$(dirname "$0")/.." && pwd)"
folder="${2-$root/target/download}"
mkdir -p -- "$folder"
folder="$(cd -- "$folder" && pwd)"
app="$folder/Skylog.app"
name="Skylog-$version.zip"

# The zip gets to its place only when it is complete. One of before would look
# like the result if this fails.
rm -f "${folder:?}/${name:?}"
work="$(mktemp -d "$folder/.make-download.XXXXXX")"
trap 'rm -rf "${work:?}"' EXIT

"$root/scripts/make-app.sh" "$folder" >&2
for key in CFBundleShortVersionString CFBundleVersion; do
  plutil -replace "$key" -string "$version" "$app/Contents/Info.plist"
done

# Replaces the signature of make-app.sh. Apple asks for the hardened runtime.
# Without a certificate the app has it too, so that it can be tried.
if [ -n "${SIGN_AS:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_AS" "$app"
else
  codesign --force --options runtime --sign - "$app"
fi

# Without extended attributes: some tools unpack those as files of their own.
pack() {
  rm -f "${work:?}/${name:?}"
  ditto -c -k --norsrc --noextattr --noqtn --noacl --keepParent "$app" "$work/$name"
}
pack

if [ -n "${SIGN_AS:-}" ]; then
  profile="${NOTARY_PROFILE:-skyed}"
  answer="$work/answer.plist"
  echo "Waiting for Apple's check. It mostly takes a few minutes." >&2
  # What counts is the status in the answer.
  xcrun notarytool submit "$work/$name" --keychain-profile "$profile" \
    --wait --timeout 30m --output-format plist >"$answer" || true
  status="$(plutil -extract status raw "$answer" 2>/dev/null)" || status=
  if [ -z "$status" ]; then
    cat "$answer" >&2
    echo "make-download.sh: no answer from Apple. notarytool says why above. Check the network and the keychain profile \"$profile\", and start again." >&2
    exit 1
  fi
  if [ "$status" != Accepted ]; then
    cat "$answer" >&2
    if id="$(plutil -extract id raw "$answer" 2>/dev/null)"; then
      # Says what is wrong with the app, once the check is over.
      xcrun notarytool log "$id" --keychain-profile "$profile" >&2 || true
    fi
    echo "make-download.sh: Apple did not accept the app. Its answer is above." >&2
    exit 1
  fi
  # Puts Apple's answer into the app, which then opens without a network, too.
  xcrun stapler staple "$app" >&2 || {
    echo "make-download.sh: Apple accepted the app, but its answer could not be put into it. Start again." >&2
    exit 1
  }
  pack
else
  echo "This download is not signed with a certificate: macOS blocks it on other Macs." >&2
fi

mv "$work/$name" "$folder/$name"
echo "$folder/$name"
