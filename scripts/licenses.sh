#!/usr/bin/env bash
# Writes THIRD-PARTY-LICENSES.txt: the crates skylog is built from, with their
# licenses. Run it when a dependency has changed. The settings are in
# about.toml, the template is about.hbs, both beside this script.
set -euo pipefail
unset CDPATH
cd "$(dirname "$0")/.."

# Another version may choose or write the texts in another way.
wanted=0.9.3
[ "$(cargo about --version 2>/dev/null)" = "cargo-about $wanted" ] || {
  echo "cargo-about $wanted is missing. Run: cargo install --locked cargo-about@$wanted --features cli" >&2
  exit 1
}

new="$(mktemp)"
trap 'rm -f "$new"' EXIT
cargo fetch --locked
# Offline, so that the file is the same at each run.
cargo about generate --locked --offline --fail -c scripts/about.toml \
  -m crates/skylog/Cargo.toml -o "$new" scripts/about.hbs

# The text for a crate without a license file has gaps for the names of its
# authors. They have to be at the end of the template then.
gaps="$(awk '
  /^=+$/ && length == 80 { heading = !heading; if (heading) crates = ""; next }
  heading && NF == 2 && $2 ~ /^[0-9]/ { crates = crates $1 "\n" }
  !heading && /<year>/ { printf "%s", crates; crates = "" }
' "$new" | sort -u)"
notices="$(sed '1,/^Copyright of the crates/d' scripts/about.hbs | tr -d ',:' | tr ' ' '\n')"
for crate in $gaps; do
  grep -qxF -- "$crate" <<<"$notices" || {
    echo "$crate has no license file: add its copyright at the end of scripts/about.hbs" >&2
    exit 1
  }
done

sed 's/^Copyright (c) <year> <.*/Copyright (c) the authors of these crates, see the end of this file/' \
  "$new" >THIRD-PARTY-LICENSES.txt
