#!/usr/bin/env bash
# Writes THIRD-PARTY-LICENSES.txt: the crates skylog is built from, with their
# licenses. Run it when a dependency has changed. The settings are in
# about.toml, the template is about.hbs, both beside this script. At the end
# come the icons of Lucide, the colors of shadcn/ui and the file of KDE that
# crates have, with their licenses.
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

# Prints the folder of the crate $1 that skylog is built with.
folder_of() {
  cargo metadata --locked --offline --format-version 1 |
    sed -n 's/.*"manifest_path":"\([^"]*\/'"$1"'-[0-9][^"/]*\)\/Cargo.toml".*/\1/p'
}

# cargo-about does not know of the icons in it: the crate says that it is under
# Apache-2.0. Read from the crate that skylog is built with, so that it is the
# text of these icons.
lucide="$(folder_of gpui-kit-assets)/LICENSE-LUCIDE"
[ -s "$lucide" ] || {
  echo "gpui-kit-assets has no LICENSE-LUCIDE any more: look where its icons come from, and under which license" >&2
  exit 1
}
# Nor of the colors, for which the crate has no license file. The one in
# scripts is LICENSE.md of the commit that the table names.
colors="$(folder_of gpui-component)/src/theme/default-colors.json"
grep -qF '"https://github.com/shadcn-ui/ui/' "$colors" || {
  echo "gpui-component does not say any more that its colors are of shadcn/ui: look where they come from, and under which license" >&2
  exit 1
}

{
  sed 's/^Copyright (c) <year> <.*/Copyright (c) the authors of these crates, see near the end of this file/' "$new"
  cat <<'END'

================================================================================
The icons of Lucide
================================================================================

The crate gpui-kit-assets has icons of Lucide, some of which come from Feather,
https://github.com/lucide-icons/lucide. They are part of skylog:

END
  cat "$lucide"
  cat <<'END'

================================================================================
The colors of shadcn/ui
================================================================================

The crate gpui-component has the table of colors of shadcn/ui,
https://github.com/shadcn-ui/ui. It is part of skylog:

END
  cat scripts/shadcn-ui-LICENSE.txt
  # cargo-about does not know of it: the crate says that it is under MIT.
  cat <<'END'

================================================================================
A file of KDE that the build for Linux has code from
================================================================================

The crate wayland-protocols-plasma has code made from the file blur.xml of
Plasma Wayland Protocols, https://invent.kde.org/libraries/plasma-wayland-protocols:

Copyright (c) 2015 Martin Gräßlin
Copyright (c) 2015 Marco Martin
License: LGPL-2.1-or-later

END
  cat scripts/LGPL-2.1.txt
} >THIRD-PARTY-LICENSES.txt
