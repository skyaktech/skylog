#!/usr/bin/env bash
# Prints the cask of a version, such as 1.2.3: the file that tells Homebrew how
# to install it.
set -euo pipefail

version="${1:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] && [ $# -le 3 ] || {
  cat >&2 <<'USAGE'
scripts/make-cask.sh VERSION ZIP [ADDRESS]

  VERSION   three numbers, such as 1.2.3
  ZIP       the download, for its checksum
  ADDRESS   where Homebrew gets the zip, for a trial (default: the release on GitHub)
USAGE
  exit 2
}
zip="${2:-}"
[ -f "$zip" ] || {
  echo "make-cask.sh: no such file: \"$zip\"" >&2
  exit 1
}
sum="$(shasum -a 256 <"$zip")"
# Homebrew fills in the version.
release='https://github.com/skyaktech/skylog/releases/download/v#{version}/Skylog-#{version}.zip'
address="${3:-$release}"

# The command is a script and not a link, so that the app starts by its full
# path. `quit` asks Skylog to quit, and never forces it.
cat <<CASK
cask "skylog" do
  version "$version"
  sha256 "${sum%% *}"

  url "$address"
  name "Skylog"
  desc "Fast viewer for huge log files"
  homepage "https://github.com/skyaktech/skylog"

  depends_on arch: :arm64
  depends_on macos: ">= :sonoma"

  app "Skylog.app"
  binary "skylog.sh", target: "skylog"

  preflight do
    File.write "#{staged_path}/skylog.sh", <<~EOS
      #!/bin/sh
      exec '#{appdir}/Skylog.app/Contents/MacOS/skylog' "\$@"
    EOS
  end

  uninstall quit: "tech.skyak.skylog"

  zap trash: "~/Library/Application Support/skylog"
end
CASK
