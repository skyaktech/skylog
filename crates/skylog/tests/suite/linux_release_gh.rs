//! What GitHub does for `scripts/get-linux-downloads.sh`, as a part of the
//! stand-in for `gh`: it starts one run, tells of it, and gives its two
//! artifacts. Spec M9-4.

use std::fs;

use crate::release_stand_ins::{Call, StandIns};

pub const START: [&str; 4] = ["gh", "workflow", "run", "linux-downloads.yml"];
/// The number of the run that the stand-in starts.
pub const NEW_RUN: &str = "31000000008";
const ARCHES: [&str; 2] = ["x86_64", "aarch64"];

/// Answers these calls and ends. All others go on to what follows it.
const ANSWERS: &str = r#"
state='STATE'
case "$1 ${2:-}" in
  "auth status")
    [ ! -f "$state/no-login" ] || { echo "You are not logged in" >&2; exit 1; }
    exit 0
    ;;
  "run list")
    list=''
    add() { [ -z "$1" ] || list="$list${list:+,}$1"; }
    if [ -f "$state/started" ]; then
      echo >>"$state/looks"
      late=1
      [ ! -f "$state/late" ] || late="$(cat "$state/late")"
      [ ! -f "$state/meanwhile" ] || add "$(cat "$state/meanwhile")"
      [ "$(grep -c '' "$state/looks")" -lt "$late" ] ||
        add '{"databaseId":NEW_RUN,"displayTitle":"'"$(cat "$state/started")"'"}'
    fi
    [ ! -f "$state/before" ] || add "$(cat "$state/before")"
    echo "[$list]"
    exit 0
    ;;
  "workflow run")
    if [ "${3:-}" = linux-downloads.yml ]; then
      [ ! -f "$state/no-start" ] || { echo "HTTP 404" >&2; exit 1; }
      version='' commit=''
      for arg; do
        case "$arg" in version=*) version="${arg#*=}" ;; commit=*) commit="${arg#*=}" ;; esac
      done
      echo "Linux downloads $version $commit" >"$state/started"
      echo "Created workflow_dispatch event for linux-downloads.yml at main"
      exit 0
    fi
    ;;
  "run watch")
    echo "it goes on"
    [ ! -f "$state/run-fails" ] || case "$*" in *--exit-status*) exit 1 ;; esac
    exit 0
    ;;
  "run download")
    dir='' names=''
    while [ $# -gt 0 ]; do
      case "$1" in
        --dir) dir="$2"; shift ;;
        --dir=*) dir="${1#*=}" ;;
        --name) names="$names $2"; shift ;;
        --name=*) names="$names ${1#*=}" ;;
      esac
      shift
    done
    for name in $names; do
      mkdir -p "$dir/$name" && cp "$state/artifacts/$name/"* "$dir/$name/" || exit 1
      # In the middle of it, with one artifact there.
      [ ! -f "$state/no-download" ] || { echo "HTTP 410" >&2; exit 1; }
    done
    echo "that is all"
    exit 0
    ;;
esac
"#;

/// The text for the stand-in.
pub fn answers(stand_ins: &StandIns) -> String {
    ANSWERS
        .replace("STATE", stand_ins.file("").to_str().expect("a plain path"))
        .replace("NEW_RUN", NEW_RUN)
}

/// Sets how `gh` answers:
///
/// - `no-login`, `no-start`, `run-fails`, `no-download`: this goes wrong
/// - `late`: the look, counted from 1, that is the first to tell of the run
/// - `before`: other runs, which are there all the time
/// - `meanwhile`: other runs, which come with the run
pub fn set(stand_ins: &StandIns, name: &str, value: &str) {
    fs::write(stand_ins.file(name), value).expect("write how gh answers");
}

/// A run, as `run list` tells it.
pub fn a_run(id: &str, title: &str) -> String {
    format!(r#"{{"databaseId":{id},"displayTitle":"{title}"}}"#)
}

/// The names of the four files, sorted.
pub fn linux_files(version: &str) -> Vec<String> {
    let mut names: Vec<String> = ARCHES
        .iter()
        .flat_map(|arch| {
            ["tar.gz", "AppImage"].map(|kind| format!("Skylog-{version}-linux-{arch}.{kind}"))
        })
        .collect();
    names.sort();
    names
}

/// What the file `name` of the artifacts has in it.
pub fn content(name: &str) -> String {
    format!("{name} of CI")
}

/// Puts the four files into the two artifacts, but for `missing`.
pub fn give_artifacts(stand_ins: &StandIns, version: &str, missing: Option<&str>) {
    for arch in ARCHES {
        let folder = stand_ins.file(&format!("artifacts/linux-{arch}"));
        fs::create_dir_all(&folder).expect("make a folder");
        let names = linux_files(version).into_iter();
        for name in names.filter(|name| name.contains(arch) && Some(name.as_str()) != missing) {
            fs::write(folder.join(&name), content(&name)).expect("write a file");
        }
    }
}

/// The values of every `-f` of the call, sorted.
pub fn inputs(call: &Call) -> Vec<&str> {
    let mut values: Vec<&str> = call
        .windows(2)
        .filter(|two| two[0] == "-f")
        .map(|two| two[1].as_str())
        .collect();
    values.sort_unstable();
    values
}
