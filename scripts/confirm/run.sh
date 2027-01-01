#!/usr/bin/env bash
# Runs in the container of scripts/confirm-gates-in-docker.sh: gets the newest
# commit of the branch into a clone of its own, and runs the
# scripts/confirm-gates.sh of that commit there.
#
# usage: run.sh OWNER/REPOSITORY BRANCH
set -euo pipefail

fail() {
  echo "confirm-gates-in-docker.sh: $1" >&2
  exit 1
}

[ $# -eq 2 ] || fail "run.sh takes a repository and a branch."
repository="$1" branch="$2"
url="https://github.com/$repository"
clone="$HOME/clone"

# The login that GH_TOKEN gives, for git too: a repository may be private.
gh auth setup-git || fail "gh could not give its login to git."
[ -d "$clone/.git" ] || git clone -q "$url" "$clone" || fail "git clone of $url failed."
cd "$clone"
git remote set-url origin "$url"
git fetch -q origin "+refs/heads/*:refs/remotes/origin/*" || fail "git fetch failed."
git rev-parse -q --verify "refs/remotes/origin/$branch" >/dev/null ||
  fail "$url has no branch $branch."
# The clone stays from run to run, and so does what is built in it.
git reset -q --hard
git clean -fdq
git checkout -q --detach "origin/$branch"
echo "$(grep PRETTY_NAME /etc/os-release | cut -d '"' -f 2), $(uname -m), $(nproc) CPUs: $branch at $(git rev-parse --short=7 HEAD)"

# The tests of the licenses ask cargo, offline, for the crates of every target,
# also those of macOS, which a build on Linux does not get.
cargo fetch --locked

# A test of confirm-gates.sh sends SIGINT, which a shell that was not started
# by a person may ignore, and with it all that it starts.
exec perl -e '$SIG{INT} = "DEFAULT"; $SIG{QUIT} = "DEFAULT"; exec @ARGV' scripts/confirm-gates.sh
