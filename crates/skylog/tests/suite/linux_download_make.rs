//! The script that makes the downloads for Linux. Spec M9-3, AC-5 to AC-10,
//! AC-12 and AC-13. No test here may run it without `SKYLOG_BINARY`, but with a
//! stand-in for cargo: it would build a release. The tool that makes an AppImage
//! is always a stand-in.

use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, File},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use tempfile::TempDir;

use crate::{
    bundle_app::{files_under, repository, tool},
    files::{temp_dir, write_file},
    linux_look::programs_without,
    release_stand_ins::{StandIns, option},
};

const SCRIPT: &str = "scripts/make-linux.sh";
const TOOL: &str = "appimagetool";
const TOOLS_SCRIPT: &str = "scripts/get-appimage-tools.sh";
/// Never the version of `Cargo.toml`.
const VERSION: &str = "12.34.56";
const RUNTIME: &[u8] = b"a runtime\n";
/// What the stand-in for the tool writes as the AppImage.
const IMAGE: &str = "an AppImage\n";

/// A program that links only glibc, and is none of the many in one file that
/// some systems have, which go by the name they are called with.
const SMALL_PROGRAM: &str = "/usr/bin/gzip";

/// What the tree has, and the file of the repository that each is. Sorted.
const FILES: [(&str, Option<&str>); 11] = [
    ("bin/skylog", None),
    (
        "share/applications/tech.skyak.skylog.desktop",
        Some("assets/linux/tech.skyak.skylog.desktop"),
    ),
    (
        "share/icons/hicolor/128x128/apps/tech.skyak.skylog.png",
        Some("assets/linux/icon-128.png"),
    ),
    (
        "share/icons/hicolor/256x256/apps/tech.skyak.skylog.png",
        Some("assets/linux/icon-256.png"),
    ),
    (
        "share/icons/hicolor/32x32/apps/tech.skyak.skylog.png",
        Some("assets/linux/icon-32.png"),
    ),
    (
        "share/icons/hicolor/48x48/apps/tech.skyak.skylog.png",
        Some("assets/linux/icon-48.png"),
    ),
    (
        "share/icons/hicolor/512x512/apps/tech.skyak.skylog.png",
        Some("assets/linux/icon-512.png"),
    ),
    (
        "share/icons/hicolor/64x64/apps/tech.skyak.skylog.png",
        Some("assets/linux/icon-64.png"),
    ),
    (
        "share/licenses/skylog/FONTS-LICENSE.txt",
        Some("assets/fonts/LICENSE"),
    ),
    ("share/licenses/skylog/LICENSE", Some("LICENSE")),
    (
        "share/licenses/skylog/THIRD-PARTY-LICENSES.txt",
        Some("THIRD-PARTY-LICENSES.txt"),
    ),
];

/// `Skylog-VERSION-linux-ARCH`.
fn name(version: &str) -> String {
    let output = tool("uname", ["-m"]);
    let arch = String::from_utf8(output.stdout).expect("text of uname");
    format!("Skylog-{version}-linux-{}", arch.trim())
}

/// The `.tar.gz` and the AppImage, in the order they are told in.
fn downloads(folder: &Path, version: &str) -> [PathBuf; 2] {
    let name = name(version);
    ["tar.gz", "AppImage"].map(|kind| folder.join(format!("{name}.{kind}")))
}

/// All that the script needs, in a folder of its own.
struct Trial {
    dir: TempDir,
    stand_ins: StandIns,
}

impl Trial {
    fn new() -> Self {
        let trial = Self {
            dir: temp_dir(),
            stand_ins: StandIns::new(),
        };
        fs::copy(SMALL_PROGRAM, trial.binary()).expect("copy a small program");
        write_file(&trial.dir, "runtime", RUNTIME);
        fs::create_dir(trial.start()).unwrap();
        trial.set_tool(&format!("printf '{IMAGE}' >\"$image\""));
        // With a given binary there is nothing to build.
        trial.stand_ins.add("cargo", "exit 1");
        trial
    }

    /// Puts a stand-in for the tool in place, which keeps the folder and the
    /// runtime it is given, and then does `body`.
    fn set_tool(&self, body: &str) {
        let keep = r#"
folder='' image='' runtime=''
while [ $# -gt 0 ]; do
  case "$1" in
    --runtime-file) runtime="$2"; shift ;;
    --runtime-file=*) runtime="${1#*=}" ;;
    *.AppImage) image="$1" ;;
    *) [ ! -d "$1" ] || folder="$1" ;;
  esac
  shift
done
rm -rf "$KEPT" "$KEPT.runtime"
cp -a "$folder" "$KEPT"
cp "$runtime" "$KEPT.runtime"
"#;
        let kept = format!("KEPT='{}'", self.kept().display());
        self.stand_ins.add(TOOL, &format!("{kept}{keep}{body}"));
    }

    fn binary(&self) -> PathBuf {
        self.dir.path().join("given")
    }

    fn runtime(&self) -> PathBuf {
        self.dir.path().join("runtime")
    }

    /// Where the script is started, empty before.
    fn start(&self) -> PathBuf {
        self.dir.path().join("start")
    }

    /// The folder for the downloads. It is not there yet.
    fn out(&self) -> PathBuf {
        self.dir.path().join("out")
    }

    /// The folder that the tool was given, as it was then.
    fn kept(&self) -> PathBuf {
        self.stand_ins.file("kept")
    }

    /// `program` with all that the script needs, not yet started.
    fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut path = OsString::from(self.stand_ins.bin());
        path.push(":");
        path.push(env::var_os("PATH").expect("a PATH"));
        let mut command = Command::new(program);
        command
            .env("PATH", path)
            .env("SKYLOG_BINARY", self.binary())
            .env("APPIMAGE_RUNTIME", self.runtime())
            .current_dir(self.start())
            .stdin(Stdio::null());
        command
    }

    /// The script with all that it needs, not yet started.
    fn script(&self) -> Command {
        self.command(repository().join(SCRIPT))
    }

    /// Makes the downloads of `VERSION` in `out`.
    #[track_caller]
    fn make(&self) -> [PathBuf; 2] {
        let output = run(self.script().arg(VERSION).arg(self.out()));
        assert_made(&output, &self.out(), VERSION)
    }
}

fn run(command: &mut Command) -> Output {
    command
        .output()
        .unwrap_or_else(|error| panic!("{command:?} does not start: {error}"))
}

/// Asserts that the script succeeded, that both downloads are in `folder`,
/// and that the last two lines on stdout are their full paths.
#[track_caller]
fn assert_made(output: &Output, folder: &Path, version: &str) -> [PathBuf; 2] {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let downloads = downloads(folder, version);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(lines.len() >= 2, "not two lines on stdout: {stdout}");
    for (told, made) in lines[lines.len() - 2..].iter().zip(&downloads) {
        assert!(made.is_file(), "no {made:?}");
        assert!(told.starts_with('/'), "not a full path: {told}");
        let told = fs::canonicalize(told).unwrap_or_else(|error| panic!("{told}: {error}"));
        assert_eq!(told, fs::canonicalize(made).unwrap());
    }
    downloads
}

/// Asserts that the script ended with `code`, that its message has `text`,
/// and that neither download is in the folder of the trial.
#[track_caller]
fn assert_refused(trial: &Trial, output: &Output, code: i32, text: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains(text), "no '{text}': {message}");
    for path in downloads(&trial.out(), VERSION) {
        assert!(!path.exists(), "{path:?} was made");
    }
}

/// Unpacks a `.tar.gz` as a user does who puts it into `~/.local`.
#[track_caller]
fn unpack(archive: &Path) -> TempDir {
    let dir = temp_dir();
    let paths = [
        archive.as_os_str(),
        OsStr::new("-C"),
        dir.path().as_os_str(),
    ];
    let strip = OsStr::new("--strip-components=1");
    let args = [OsStr::new("-xzf")].into_iter().chain(paths);
    tool("tar", args.chain([strip]));
    dir
}

/// What `tar` tells of each entry of an archive, as its words.
#[track_caller]
fn entries(archive: &Path, options: &[&str]) -> Vec<Vec<String>> {
    let output = run(Command::new("tar").args(options).arg("-tvzf").arg(archive));
    assert!(output.status.success(), "{output:?}");
    let told = String::from_utf8(output.stdout).expect("text of tar");
    told.lines()
        .map(|line| line.split_whitespace().map(str::to_owned).collect())
        .collect()
}

// AC-5

/// Asserts that the script does not take `version`, says so, and makes
/// nothing.
#[track_caller]
fn assert_no_version(version: Option<&str>) {
    let trial = Trial::new();
    let mut script = trial.script();
    if let Some(version) = version {
        script.arg(version).arg(trial.out());
    }
    let output = run(&mut script);
    assert_refused(&trial, &output, 2, "three numbers");
    assert!(!trial.out().exists(), "{version:?}: a folder was made");
    assert_nothing_at_start(&trial);
}

#[track_caller]
fn assert_nothing_at_start(trial: &Trial) {
    let made = fs::read_dir(trial.start()).unwrap().count();
    assert_eq!(made, 0, "something was made where it was started");
    let calls = trial.stand_ins.calls();
    assert!(calls.is_empty(), "{calls:?}");
}

#[test]
fn m9_3_ac5_a_first_argument_that_is_no_version() {
    for version in ["v1.2.3", "1.2", "1.2.3-beta", "1.2.3.4", "1.2.3/x", ""] {
        assert_no_version(Some(version));
    }
}

#[test]
fn m9_3_ac5_no_argument() {
    assert_no_version(None);
    for path in downloads(&repository().join("target/linux"), "") {
        assert!(!path.exists(), "{path:?} was made without a version");
    }
}

/// Asserts that the script tells how it is called for `args` after a version,
/// and makes nothing.
#[track_caller]
fn assert_wrong_call(trial: &Trial, args: &[&OsStr]) {
    let output = run(trial.script().arg(VERSION).args(args));
    assert_refused(trial, &output, 2, "make-linux.sh VERSION [FOLDER]");
    assert!(!trial.out().exists(), "{args:?}: a folder was made");
    assert_nothing_at_start(trial);
}

#[test]
fn m9_3_ac5_a_third_argument() {
    let trial = Trial::new();
    let out = trial.out();
    assert_wrong_call(&trial, &[out.as_os_str(), OsStr::new("more")]);
}

#[test]
fn m9_3_ac5_a_folder_that_starts_with_a_dash() {
    for argument in ["--fast", "-f"] {
        assert_wrong_call(&Trial::new(), &[OsStr::new(argument)]);
    }
}

// AC-6

#[test]
fn m9_3_ac6_both_files_in_a_folder_that_is_not_there() {
    let trial = Trial::new();
    let before = fs::read(trial.binary()).unwrap();
    let folder = trial.out().join("not there/nor this");
    let output = run(trial.script().arg(VERSION).arg(&folder));
    let [archive, image] = assert_made(&output, &folder, VERSION);
    assert!(!entries(&archive, &[]).is_empty(), "nothing in {archive:?}");
    assert_eq!(fs::read_to_string(image).unwrap(), IMAGE);
    let after = fs::read(trial.binary()).unwrap();
    assert!(after == before, "the given binary has changed");
}

#[test]
fn m9_3_ac6_every_path_is_from_where_one_is() {
    let trial = Trial::new();
    let output = run(trial
        .script()
        .args([VERSION, "out"])
        .env("SKYLOG_BINARY", "given")
        .env("APPIMAGE_RUNTIME", "runtime")
        .current_dir(trial.dir.path()));
    assert_made(&output, &trial.out(), VERSION);
}

// AC-7

#[test]
fn m9_3_ac7_a_binary_that_is_not_there() {
    let trial = Trial::new();
    let path = trial.dir.path().join("nothing-here");
    let mut script = trial.script();
    script.env("SKYLOG_BINARY", &path);
    let output = run(script.arg(VERSION).arg(trial.out()));
    assert_refused(&trial, &output, 1, path.to_str().unwrap());
}

#[test]
fn m9_3_ac7_a_folder_as_the_binary() {
    let trial = Trial::new();
    let path = trial.dir.path().join("a-folder");
    fs::create_dir(&path).unwrap();
    let mut script = trial.script();
    script.env("SKYLOG_BINARY", &path);
    let output = run(script.arg(VERSION).arg(trial.out()));
    assert_refused(&trial, &output, 1, path.to_str().unwrap());
}

#[test]
fn m9_3_ac7_no_tool() {
    let trial = Trial::new();
    let programs = programs_without(TOOL);
    let mut script = trial.script();
    script.env("PATH", programs.path());
    let output = run(script.arg(VERSION).arg(trial.out()));
    assert_refused(&trial, &output, 1, TOOLS_SCRIPT);
}

#[test]
fn m9_3_ac7_no_runtime_named() {
    let trial = Trial::new();
    let mut script = trial.script();
    script.env_remove("APPIMAGE_RUNTIME");
    let output = run(script.arg(VERSION).arg(trial.out()));
    assert_refused(&trial, &output, 1, TOOLS_SCRIPT);
}

#[test]
fn m9_3_ac7_a_runtime_that_is_no_file() {
    let trial = Trial::new();
    for path in [trial.dir.path().join("nothing-here"), trial.start()] {
        let mut script = trial.script();
        script.env("APPIMAGE_RUNTIME", path);
        let output = run(script.arg(VERSION).arg(trial.out()));
        assert_refused(&trial, &output, 1, TOOLS_SCRIPT);
    }
}

// AC-8

#[test]
fn m9_3_ac8_the_archive_has_these_files_and_no_others() {
    let trial = Trial::new();
    let [archive, _] = trial.make();
    let output = tool("tar", [OsStr::new("-tzf"), archive.as_os_str()]);
    let told = String::from_utf8(output.stdout).expect("text of tar");
    let mut files: Vec<&str> = told.lines().filter(|name| !name.ends_with('/')).collect();
    files.sort_unstable();
    let name = name(VERSION);
    let expected = FILES.map(|(file, _)| format!("{name}/{file}"));
    assert_eq!(files, expected);

    let tree = unpack(&archive);
    for (file, source) in FILES {
        let path = tree.path().join(file);
        let kind = fs::symlink_metadata(&path).unwrap().file_type();
        assert!(kind.is_file(), "{file} is a link");
        if let Some(source) = source {
            let same = fs::read(path).unwrap() == fs::read(repository().join(source)).unwrap();
            assert!(same, "{file} is not {source}");
        }
    }
}

#[test]
fn m9_3_ac8_the_binary_runs_as_the_given_one() {
    let trial = Trial::new();
    let [archive, _] = trial.make();
    let tree = unpack(&archive);
    let input = write_file(&trial.dir, "input", b"no archive\n");
    // The second fails: the input is not compressed.
    for (args, code) in [(["-n", "-c"], 0), (["-d", "-c"], 1)] {
        let [given, made] = [trial.binary(), tree.path().join("bin/skylog")].map(|program| {
            let input = File::open(&input).unwrap();
            run(Command::new(program).args(args).stdin(input))
        });
        assert_eq!(given.status.code(), Some(code), "{given:?}");
        assert_eq!(made.status.code(), Some(code), "{made:?}");
        assert_eq!(made.stdout, given.stdout, "{args:?}");
    }
}

/// With a target in the settings of cargo, the binary gets to a folder that
/// only cargo knows.
#[test]
fn the_archive_has_what_was_just_built() {
    let trial = Trial::new();
    let told = format!(
        r#"{{"reason":"compiler-artifact","executable":"{}","fresh":false}}"#,
        trial.binary().display()
    );
    let body = format!(
        r#"echo '{{"reason":"compiler-artifact","executable":null}}'
echo '{told}'
echo '{{"reason":"build-finished","success":true}}'"#
    );
    trial.stand_ins.add("cargo", &body);
    trial.stand_ins.add("dpkg-query", "exit 1");
    let mut script = trial.script();
    script.env_remove("SKYLOG_BINARY");
    let output = run(script.arg(VERSION).arg(trial.out()));
    let [archive, _] = assert_made(&output, &trial.out(), VERSION);
    let tree = unpack(&archive);
    let program = tree.path().join("bin/skylog");
    let input = File::open(trial.runtime()).unwrap();
    let packed = run(Command::new(program).args(["-n", "-c"]).stdin(input));
    assert!(packed.status.success(), "{packed:?}");
    let input = File::open(trial.runtime()).unwrap();
    let given = run(Command::new(trial.binary()).args(["-n", "-c"]).stdin(input));
    assert_eq!(packed.stdout, given.stdout);
}

// AC-9

#[track_caller]
fn assert_owners_and_modes(archive: &Path) {
    let name = name(VERSION);
    let numbers = entries(archive, &["--numeric-owner"]);
    let names = entries(archive, &[]);
    assert!(!numbers.is_empty(), "nothing in {archive:?}");
    assert_eq!(numbers.len(), names.len());
    for (entry, named) in numbers.iter().zip(&names) {
        let path = entry.last().unwrap();
        let file = path.strip_prefix(&format!("{name}/"));
        let file = file.unwrap_or_else(|| panic!("{path} is not in {name}/"));
        assert_eq!(entry[1], "0/0", "{path}");
        assert_eq!(named[1], "root/root", "{path}");
        let mode = match file {
            "bin/skylog" => "-rwxr-xr-x",
            _ if path.ends_with('/') => "drwxr-xr-x",
            _ => "-rw-r--r--",
        };
        assert_eq!(entry[0], mode, "{path}");
    }
}

#[test]
fn m9_3_ac9_the_owners_and_the_modes_in_the_archive() {
    let trial = Trial::new();
    let [archive, _] = trial.make();
    assert_owners_and_modes(&archive);
}

#[test]
fn m9_3_ac9_the_modes_do_not_come_from_who_makes_it() {
    let trial = Trial::new();
    let output = run(trial
        .command("bash")
        .args(["-c", "umask 077; exec \"$0\" \"$@\""])
        .arg(repository().join(SCRIPT))
        .arg(VERSION)
        .arg(trial.out()));
    let [archive, _] = assert_made(&output, &trial.out(), VERSION);
    assert_owners_and_modes(&archive);
}

#[test]
fn m9_3_ac9_unpacked_without_its_folder() {
    let trial = Trial::new();
    let [archive, _] = trial.make();
    let tree = unpack(&archive);
    assert_eq!(files_under(tree.path()), FILES.map(|(file, _)| file));
    let mode = fs::metadata(tree.path().join("bin/skylog"));
    let mode = mode.unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111, "bin/skylog may not be run: {mode:o}");
}

// AC-10

/// The libraries of a program that neither glibc has nor the list of AC-10.
fn other_libraries(program: &Path) -> Vec<String> {
    let known = [
        "linux-vdso.so.1",
        "libc.so.6",
        "libm.so.6",
        "libdl.so.2",
        "libpthread.so.0",
        "librt.so.1",
        "libresolv.so.2",
        "libutil.so.1",
        "libgcc_s.so.1",
        "libxcb.so.1",
        "libxcb-xkb.so.1",
        "libxkbcommon.so.0",
        "libxkbcommon-x11.so.0",
        "libXau.so.6",
        "libXdmcp.so.6",
        "libbsd.so.0",
        "libmd.so.0",
    ];
    // It fails for what is no program, or links nothing.
    let output = run(Command::new("ldd").arg(program));
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next()?.rsplit('/').next())
        .filter(|name| name.contains(".so"))
        .filter(|name| !name.starts_with("ld-linux") && !known.contains(name))
        .map(str::to_owned)
        .collect()
}

#[test]
fn m9_3_ac10_a_library_that_is_not_on_the_list() {
    let (program, libraries) = ["bash", "tar", "gzip", "git", "curl"]
        .map(|name| Path::new("/usr/bin").join(name))
        .into_iter()
        .map(|program| (program.clone(), other_libraries(&program)))
        .filter(|(_, libraries)| !libraries.is_empty())
        .min_by_key(|(_, libraries)| libraries.len())
        .expect("no program here links a library outside the list");
    let trial = Trial::new();
    fs::copy(&program, trial.binary()).unwrap();
    let output = run(trial.script().arg(VERSION).arg(trial.out()));
    assert_refused(&trial, &output, 1, "");
    let message = String::from_utf8_lossy(&output.stderr);
    let told = libraries.iter().any(|name| message.contains(name));
    assert!(told, "none of {libraries:?} of {program:?}: {message}");
}

// AC-12

#[test]
fn m9_3_ac12_the_tool_is_called_once_with_the_runtime() {
    let trial = Trial::new();
    trial.make();
    let calls = trial.stand_ins.calls();
    let calls: Vec<_> = calls.iter().filter(|call| call[0] == TOOL).collect();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let image = format!("{}.AppImage", name(VERSION));
    let is_image = |word: &String| Path::new(word).file_name() == Some(OsStr::new(&image));
    assert!(calls[0].iter().any(is_image), "no {image}: {calls:?}");
    assert!(option(calls[0], "--runtime-file").is_some(), "{calls:?}");
    let runtime = fs::read(trial.stand_ins.file("kept.runtime"));
    assert_eq!(runtime.expect("the runtime it was given"), RUNTIME);
}

#[test]
fn m9_3_ac12_the_folder_that_the_tool_is_given() {
    let trial = Trial::new();
    let [archive, _] = trial.make();
    let kept = trial.kept();
    let tree = unpack(&archive);
    let files = files_under(tree.path());
    assert_eq!(files_under(&kept.join("usr")), files);
    for file in files {
        let same = fs::read(kept.join("usr").join(&file)).unwrap()
            == fs::read(tree.path().join(&file)).unwrap();
        assert!(same, "{file} is not that of the archive");
    }

    let app_run = fs::read_link(kept.join("AppRun")).expect("AppRun as a link");
    assert_eq!(app_run, Path::new("usr/bin/skylog"));
    for (file, source) in [
        (
            "tech.skyak.skylog.desktop",
            "assets/linux/tech.skyak.skylog.desktop",
        ),
        ("tech.skyak.skylog.png", "assets/linux/icon-256.png"),
        (".DirIcon", "assets/linux/icon-256.png"),
    ] {
        let bytes = fs::read(kept.join(file)).unwrap_or_else(|error| panic!("{file}: {error}"));
        let same = bytes == fs::read(repository().join(source)).unwrap();
        assert!(same, "{file} is not {source}");
    }
}

#[test]
fn m9_3_ac12_a_tool_that_fails() {
    for before in ["", "echo half >\"$image\"\n"] {
        let trial = Trial::new();
        trial.set_tool(&format!("{before}echo 'no luck' >&2\nexit 3"));
        let output = run(trial.script().arg(VERSION).arg(trial.out()));
        assert_refused(&trial, &output, 1, "");
        let calls = trial.stand_ins.calls();
        assert!(calls.iter().any(|call| call[0] == TOOL), "{calls:?}");
    }
}

// AC-13

#[test]
fn m9_3_ac13_a_second_run_makes_both_anew_and_leaves_the_rest() {
    let trial = Trial::new();
    let downloads = trial.make();
    for path in &downloads {
        fs::write(path, "old").unwrap();
    }
    let keep = trial.out().join("keep.txt");
    fs::write(&keep, "keep").unwrap();

    let [archive, image] = trial.make();
    let tree = unpack(&archive);
    assert_eq!(files_under(tree.path()), FILES.map(|(file, _)| file));
    assert_eq!(fs::read_to_string(image).unwrap(), IMAGE);
    assert_eq!(fs::read_to_string(&keep).expect("keep.txt"), "keep");
}

fn git_status() -> String {
    // It must not take the lock of someone who commits meanwhile.
    let root = repository();
    let args = ["--no-optional-locks", "-C", root.to_str().unwrap()];
    let output = tool("git", args.into_iter().chain(["status", "--porcelain"]));
    String::from_utf8(output.stdout).expect("text of git")
}

#[test]
fn m9_3_ac13_git_sees_no_change_for_a_folder_outside() {
    let before = git_status();
    Trial::new().make();
    assert_eq!(git_status(), before);
}

/// Takes the downloads of a test out of `target/linux`.
struct Cleared {
    folder: PathBuf,
    version: &'static str,
}

impl Drop for Cleared {
    fn drop(&mut self) {
        for path in downloads(&self.folder, self.version) {
            let _ = fs::remove_file(path);
        }
        // Stays if anything else is in it.
        let _ = fs::remove_dir(&self.folder);
    }
}

#[test]
fn m9_3_ac13_git_sees_no_change_for_the_folder_without_an_argument() {
    let cleared = Cleared {
        folder: repository().join("target/linux"),
        version: "12.34.57",
    };
    let trial = Trial::new();
    let before = git_status();
    let output = run(trial.script().arg(cleared.version));
    assert_made(&output, &cleared.folder, cleared.version);
    assert_eq!(git_status(), before);
}
