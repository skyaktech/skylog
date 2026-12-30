//! The script that gets the downloads for Linux from CI. Spec M9-4, AC-2 to
//! AC-4. It runs only with a stand-in for `gh`.

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use crate::{
    bundle_app::repository,
    files::temp_dir,
    linux_release_gh::{
        NEW_RUN, START, a_run, answers, content, give_artifacts, inputs, linux_files, set,
    },
    release_stand_ins::{Call, StandIns, has, is, only, option},
};

const SCRIPT: &str = "scripts/get-linux-downloads.sh";
const VERSION: &str = "1.2.3";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER_COMMIT: &str = "76543210fedcba9876543210fedcba9876543210";
const OLD_RUN: &str = "31000000001";
const LIST: [&str; 3] = ["gh", "run", "list"];
const WATCH: [&str; 3] = ["gh", "run", "watch"];
const DOWNLOAD: [&str; 3] = ["gh", "run", "download"];

/// A `gh` with which all goes well.
fn github() -> StandIns {
    let stand_ins = StandIns::new();
    stand_ins.add("gh", &format!("{}\nexit 1", answers(&stand_ins)));
    give_artifacts(&stand_ins, VERSION, None);
    stand_ins
}

/// Runs the script to its end, from the folder `start`.
#[track_caller]
fn get(stand_ins: &StandIns, start: &Path, args: &[&str]) -> Output {
    let mut path = OsString::from(stand_ins.bin());
    path.push(":");
    path.push(env::var_os("PATH").expect("a PATH"));
    let output = Command::new(repository().join(SCRIPT))
        .args(args)
        .env("PATH", path)
        .env("POLL_SECONDS", "0")
        .current_dir(start)
        .stdin(Stdio::null())
        .output();
    output.unwrap_or_else(|error| panic!("{SCRIPT} does not start: {error}"))
}

/// Every file in the folder and below it, with its text. `None` without the
/// folder.
fn files_in(folder: &Path) -> Option<BTreeMap<PathBuf, String>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).ok()? {
        let path = entry.expect("read a folder").path();
        if path.is_dir() {
            found.extend(files_in(&path).expect("a folder"));
        } else {
            let text = fs::read_to_string(&path).expect("read a file");
            found.insert(path, text);
        }
    }
    Some(found)
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn title(version: &str, commit: &str) -> String {
    format!("Linux downloads {version} {commit}")
}

// AC-2

/// Asserts that the script refuses `args`, where `FOLDER` stands for a
/// folder, and starts and changes nothing.
#[track_caller]
fn assert_refused(prepare: impl Fn(&StandIns), args: &[&str], code: i32, text: &str) {
    for is_there in [true, false] {
        let stand_ins = github();
        prepare(&stand_ins);
        let start = temp_dir();
        let folder = start.path().join("folder");
        if is_there {
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("notes.txt"), "mine").unwrap();
        }
        let before = files_in(&folder);
        let args: Vec<&str> = args
            .iter()
            .map(|&arg| match arg {
                "FOLDER" => folder.to_str().unwrap(),
                _ => arg,
            })
            .collect();

        let output = get(&stand_ins, start.path(), &args);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
        let message = stderr(&output);
        assert!(message.contains(text), "{args:?}: no '{text}': {message}");
        let calls = stand_ins.calls();
        let started = calls.iter().any(|call| is(call, &START[..3]));
        assert!(!started, "{args:?}: {calls:#?}");
        assert_eq!(files_in(&folder), before, "{args:?}");
    }
}

#[test]
fn m9_4_ac2_any_number_of_arguments_but_three() {
    for args in [
        &[][..],
        &[VERSION],
        &[VERSION, COMMIT],
        &[VERSION, COMMIT, "FOLDER", "more"],
    ] {
        assert_refused(|_| {}, args, 2, "three numbers");
    }
}

#[test]
fn m9_4_ac2_a_first_argument_that_is_no_version() {
    for version in ["", "1.2", "1.2.3.4", "v1.2.3", "1.2.3-rc1", "1.2.x"] {
        assert_refused(|_| {}, &[version, COMMIT, "FOLDER"], 2, "three numbers");
    }
}

#[test]
fn m9_4_ac2_a_second_argument_that_is_no_commit() {
    let longer = format!("{COMMIT}0");
    let no_hex = COMMIT.replace('f', "g");
    for commit in ["", "main", "HEAD", &COMMIT[..39], &longer, &no_hex] {
        assert_refused(|_| {}, &[VERSION, commit, "FOLDER"], 2, "commit");
    }
}

#[test]
fn m9_4_ac2_github_without_a_login() {
    let no_login = |stand_ins: &StandIns| set(stand_ins, "no-login", "");
    assert_refused(no_login, &[VERSION, COMMIT, "FOLDER"], 1, "gh auth login");
}

// AC-3

/// Asserts that the four files of the run are in `folder`, and that the last
/// four lines on stdout are their paths.
#[track_caller]
fn assert_got(output: &Output, start: &Path, folder: &Path) {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let files = files_in(folder).unwrap_or_else(|| panic!("no folder {folder:?}"));
    let mut expected = BTreeSet::new();
    for name in linux_files(VERSION) {
        let path = folder.join(&name);
        let found = files.get(&path);
        assert_eq!(found, Some(&content(&name)), "{name} in {files:#?}");
        expected.insert(fs::canonicalize(path).unwrap());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    let last = &lines[lines.len().saturating_sub(4)..];
    let told: BTreeSet<PathBuf> = last
        .iter()
        // The folder for temporary files may be reached through a link.
        .map(|line| fs::canonicalize(start.join(line)))
        .map(|path| path.unwrap_or_else(|error| panic!("{error}: {stdout}")))
        .collect();
    assert_eq!(told, expected, "{stdout}");
}

/// Asserts that only the new run was watched, and that its artifacts were got.
#[track_caller]
fn assert_only_the_new_run(calls: &[Call]) {
    let watch = &calls[only(calls, &WATCH)];
    let download = &calls[only(calls, &DOWNLOAD)];
    for call in [watch, download] {
        assert!(has(call, NEW_RUN), "{call:?}");
        assert!(!has(call, OLD_RUN), "{call:?}");
    }
}

#[test]
fn m9_4_ac3_the_files_of_the_run_it_starts() {
    let stand_ins = github();
    let start = temp_dir();
    let folder = start.path().join("folder");
    let args = [VERSION, COMMIT, folder.to_str().unwrap()];
    assert_got(&get(&stand_ins, start.path(), &args), start.path(), &folder);

    let calls = stand_ins.calls();
    let begin = only(&calls, &START);
    assert_eq!(option(&calls[begin], "--ref"), Some("main"));
    let expected = [format!("commit={COMMIT}"), format!("version={VERSION}")];
    assert_eq!(inputs(&calls[begin]), expected);

    let watch = only(&calls, &WATCH);
    let download = only(&calls, &DOWNLOAD);
    assert!(begin < watch && watch < download, "{calls:#?}");
    assert_only_the_new_run(&calls);
    assert!(has(&calls[watch], "--exit-status"), "{:?}", calls[watch]);

    let lists: Vec<usize> = (0..calls.len())
        .filter(|&at| is(&calls[at], &LIST))
        .collect();
    assert_eq!(lists.len(), 2, "{calls:#?}");
    assert!(lists[0] < begin && begin < lists[1], "{calls:#?}");
    for at in lists {
        let call = &calls[at];
        assert_eq!(option(call, "--workflow"), Some("linux-downloads.yml"));
        assert_eq!(option(call, "--json"), Some("databaseId,displayTitle"));
    }
    for call in &calls {
        let is_known = [&START[..], &LIST, &WATCH, &DOWNLOAD]
            .iter()
            .any(|known| is(call, known));
        assert!(is_known || is(call, &["gh", "auth", "status"]), "{call:?}");
    }
}

#[test]
fn m9_4_ac3_a_folder_two_levels_down() {
    let start = temp_dir();
    let deep = start.path().join("not there/nor this");
    let output = get(
        &github(),
        start.path(),
        &[VERSION, COMMIT, deep.to_str().unwrap()],
    );
    assert_got(&output, start.path(), &deep);

    // From where the script was started.
    let output = get(&github(), start.path(), &[VERSION, COMMIT, "one/two"]);
    assert_got(&output, start.path(), &start.path().join("one/two"));
}

#[test]
fn m9_4_ac3_what_else_the_folder_has_stays() {
    let start = temp_dir();
    let folder = start.path();
    // One of these four, too, from an earlier time: the new one is there then.
    let again = &linux_files(VERSION)[0];
    fs::write(folder.join(again), "old").unwrap();
    let others = ["notes.txt", "Skylog-1.2.2-linux-x86_64.tar.gz"];
    for name in others {
        fs::write(folder.join(name), "mine").unwrap();
    }
    let args = [VERSION, COMMIT, folder.to_str().unwrap()];
    assert_got(&get(&github(), start.path(), &args), start.path(), folder);
    for name in others {
        let text = fs::read_to_string(folder.join(name));
        assert_eq!(text.ok().as_deref(), Some("mine"), "{name}");
    }
}

#[test]
fn m9_4_ac3_a_run_of_the_same_title_from_before() {
    let stand_ins = github();
    // The new run comes only at the third look.
    set(&stand_ins, "late", "3");
    let before = [
        a_run(OLD_RUN, &title(VERSION, COMMIT)),
        a_run("31000000000", "fix(M9-3): build both, and look before"),
    ];
    set(&stand_ins, "before", &before.join(","));
    let start = temp_dir();
    let folder = start.path().join("folder");
    let args = [VERSION, COMMIT, folder.to_str().unwrap()];
    let output = get(&stand_ins, start.path(), &args);
    assert_got(&output, start.path(), &folder);
    assert_only_the_new_run(&stand_ins.calls());
}

#[test]
fn m9_4_ac3_a_run_of_another_title_that_comes_meanwhile() {
    let stand_ins = github();
    let meanwhile = [
        a_run("31000000010", &title(VERSION, OTHER_COMMIT)),
        a_run("31000000009", &title("1.2.4", COMMIT)),
    ];
    set(&stand_ins, "meanwhile", &meanwhile.join(","));
    set(&stand_ins, "late", "2");
    let start = temp_dir();
    let folder = start.path().join("folder");
    let args = [VERSION, COMMIT, folder.to_str().unwrap()];
    let output = get(&stand_ins, start.path(), &args);
    assert_got(&output, start.path(), &folder);
    assert_only_the_new_run(&stand_ins.calls());
}

#[test]
fn m9_4_ac3_a_run_that_comes_at_the_last_look() {
    let stand_ins = github();
    set(&stand_ins, "late", "60");
    let start = temp_dir();
    let folder = start.path().join("folder");
    let args = [VERSION, COMMIT, folder.to_str().unwrap()];
    let output = get(&stand_ins, start.path(), &args);
    assert_got(&output, start.path(), &folder);
}

// AC-4

/// Asserts that the script fails with a message that has each of `texts`, and
/// leaves none of the four files that was not there. Gives the calls.
#[track_caller]
fn assert_fails(prepare: impl Fn(&StandIns), texts: &[&str]) -> Vec<Call> {
    let mut calls = Vec::new();
    let names = linux_files(VERSION);
    for old in [None, Some(&names[0])] {
        let stand_ins = github();
        prepare(&stand_ins);
        let start = temp_dir();
        let folder = start.path().join("folder");
        if let Some(old) = old {
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join(old), "old").unwrap();
        }

        let args = [VERSION, COMMIT, folder.to_str().unwrap()];
        let output = get(&stand_ins, start.path(), &args);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let message = stderr(&output);
        for text in texts {
            assert!(message.contains(text), "no '{text}': {message}");
        }
        for path in files_in(&folder).unwrap_or_default().into_keys() {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            let is_new = names.contains(&name) && Some(&name) != old;
            assert!(!is_new, "{path:?} is there");
        }
        calls = stand_ins.calls();
    }
    calls
}

#[test]
fn m9_4_ac4_a_workflow_that_does_not_start() {
    let calls = assert_fails(|gh| set(gh, "no-start", ""), &["did not start"]);
    only(&calls, &START);
}

#[test]
fn m9_4_ac4_a_run_that_never_comes() {
    let never = |gh: &StandIns| {
        set(gh, "late", "1000");
        // This one is not it.
        set(gh, "before", &a_run(OLD_RUN, &title(VERSION, COMMIT)));
    };
    let calls = assert_fails(never, &["did not start"]);
    let start = only(&calls, &START);
    let looks = |calls: &[Call]| calls.iter().filter(|call| is(call, &LIST)).count();
    assert_eq!(looks(&calls[..start]), 1, "before it starts");
    assert_eq!(looks(&calls[start..]), 60, "after that");
    assert!(!calls.iter().any(|call| is(call, &WATCH)), "{calls:#?}");
}

#[test]
fn m9_4_ac4_a_run_that_fails() {
    let place = format!("https://github.com/skyaktech/skylog/actions/runs/{NEW_RUN}");
    assert_fails(|gh| set(gh, "run-fails", ""), &["failed", &place]);
}

#[test]
fn m9_4_ac4_artifacts_that_cannot_be_downloaded() {
    assert_fails(|gh| set(gh, "no-download", ""), &["artifacts"]);
}

#[test]
fn m9_4_ac4_a_file_that_the_artifacts_do_not_have() {
    for name in linux_files(VERSION) {
        let without = |gh: &StandIns| {
            fs::remove_dir_all(gh.file("artifacts")).unwrap();
            give_artifacts(gh, VERSION, Some(&name));
        };
        assert_fails(without, &[&name]);
    }
}
