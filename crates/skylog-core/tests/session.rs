//! The session as text, and whether a file is as it was. Spec M7-2, AC-1 to
//! AC-4.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::FileExt as _;
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use serde_json::{Value, json};
use skylog_core::session::{
    ChipSession, Session, Stamp, TabSession, WindowPlace, from_json, stamp, to_json,
};
use tempfile::TempDir;

/// The text of AC-2.
const EXAMPLE: &str = r#"{
  "version": 1,
  "window": { "x": 100, "y": 80, "width": 1100, "height": 760 },
  "front": 1,
  "tabs": [
    { "path": "/var/log/app.log", "size": 648, "start": "9c1185a5c5e9fc54" },
    {
      "path": "/var/log/web.log", "size": 0, "start": "cbf29ce484222325",
      "chips": [
        { "text": "error", "color": 0 },
        { "text": "user=\\d+", "exclude": true, "regex": true, "match_case": true, "on": false, "color": 1 }
      ],
      "in_place": true, "follow": true,
      "marks": [[5, 5], [100, 180]],
      "top": 400, "lower_top": 371
    }
  ]
}
"#;

/// A tab with only what it must have.
fn plain(path: &str, stamp: Stamp) -> TabSession {
    TabSession {
        path: path.into(),
        stamp,
        chips: vec![],
        in_place: false,
        follow: false,
        marks: vec![],
        top: 1,
        lower_top: None,
    }
}

/// The session that [`EXAMPLE`] tells of.
fn example() -> Session {
    let app = Stamp {
        size: 648,
        start: 0x9c11_85a5_c5e9_fc54,
    };
    let web = Stamp {
        size: 0,
        start: 0xcbf2_9ce4_8422_2325,
    };
    Session {
        window: Some(WindowPlace {
            x: 100.0,
            y: 80.0,
            width: 1100.0,
            height: 760.0,
        }),
        front: 1,
        tabs: vec![
            plain("/var/log/app.log", app),
            TabSession {
                chips: vec![
                    ChipSession {
                        text: "error".into(),
                        exclude: false,
                        regex: false,
                        match_case: false,
                        on: true,
                        color: 0,
                    },
                    ChipSession {
                        text: r"user=\d+".into(),
                        exclude: true,
                        regex: true,
                        match_case: true,
                        on: false,
                        color: 1,
                    },
                ],
                in_place: true,
                follow: true,
                marks: vec![(5, 5), (100, 180)],
                top: 400,
                lower_top: Some(371),
                ..plain("/var/log/web.log", web)
            },
        ],
    }
}

/// [`EXAMPLE`] after `change`.
fn changed(change: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(EXAMPLE).expect("the example is JSON");
    change(&mut value);
    value.to_string()
}

fn remove(object: &mut Value, name: &str) {
    let removed = object.as_object_mut().expect("an object").remove(name);
    assert!(removed.is_some(), "the example has no {name}");
}

// AC-1

fn chips() -> impl Strategy<Value = Vec<ChipSession>> {
    let chip = (
        any::<String>(),
        any::<[bool; 4]>(),
        prop_oneof![0..8usize, any::<usize>()],
    )
        .prop_map(
            |(text, [exclude, regex, match_case, on], color)| ChipSession {
                text,
                exclude,
                regex,
                match_case,
                on,
                color,
            },
        );
    prop::collection::vec(chip, 0..=8)
}

/// Ranges that do not touch: from the gap before each, and its length.
fn marks() -> impl Strategy<Value = Vec<(u64, u64)>> {
    prop::collection::vec((0..1_000_000_000_u64, 0..1_000_000_u64), 0..20).prop_map(|parts| {
        let mut next = 1;
        parts
            .into_iter()
            .map(|(gap, more)| {
                let (first, last) = (next + gap, next + gap + more);
                next = last + 2;
                (first, last)
            })
            .collect()
    })
}

fn paths() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<String>(),
        "(/[a-z \"'\\\\čž日本🦀.]{1,12}){1,4}",
        Just("/var/log/a \"quoted\" \\ name\n.log".to_string()),
    ]
}

fn tabs() -> impl Strategy<Value = TabSession> {
    (
        (paths(), any::<u64>(), any::<u64>()),
        chips(),
        any::<(bool, bool)>(),
        marks(),
        1..=u64::MAX,
        prop::option::of(1..=u64::MAX),
    )
        .prop_map(
            |((path, size, start), chips, (in_place, follow), marks, top, lower_top)| TabSession {
                path,
                stamp: Stamp { size, start },
                chips,
                in_place,
                follow,
                marks,
                top,
                lower_top,
            },
        )
}

/// A quarter of a pixel is as fine as a window is placed.
fn places() -> impl Strategy<Value = WindowPlace> {
    let quarters = |range: std::ops::Range<i32>| range.prop_map(|n| n as f32 / 4.0);
    (
        quarters(-40_000..40_000),
        quarters(-40_000..40_000),
        quarters(1..40_000),
        quarters(1..40_000),
    )
        .prop_map(|(x, y, width, height)| WindowPlace {
            x,
            y,
            width,
            height,
        })
}

fn sessions() -> impl Strategy<Value = Session> {
    (
        prop::option::of(places()),
        prop::collection::vec(tabs(), 0..=20),
        any::<prop::sample::Index>(),
    )
        .prop_map(|(window, tabs, front)| Session {
            window,
            front: if tabs.is_empty() {
                0
            } else {
                front.index(tabs.len())
            },
            tabs,
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn ac1_a_session_comes_back_as_it_was(session in sessions()) {
        prop_assert_eq!(from_json(&to_json(&session)), Ok(session));
    }
}

#[test]
fn ac1_the_example_comes_back_as_it_was() {
    assert_eq!(from_json(&to_json(&example())), Ok(example()));
    let empty = Session {
        window: None,
        front: 0,
        tabs: vec![],
    };
    assert_eq!(from_json(&to_json(&empty)), Ok(empty));
}

// AC-2

#[test]
fn ac2_the_example_is_read() {
    assert_eq!(from_json(EXAMPLE), Ok(example()));
}

#[test]
fn ac2_the_text_has_the_form_of_the_example() {
    let text = to_json(&example());
    let value: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(value["version"], 1);
    assert_eq!(value["front"], 1);
    for (name, expected) in [
        ("x", 100.0),
        ("y", 80.0),
        ("width", 1100.0),
        ("height", 760.0),
    ] {
        assert_eq!(value["window"][name].as_f64(), Some(expected), "{name}");
    }
    let tabs = value["tabs"].as_array().expect("a list of tabs");
    assert_eq!(tabs.len(), 2);
    assert_eq!(tabs[0]["path"], "/var/log/app.log");
    assert_eq!(tabs[0]["size"], 648);
    assert_eq!(tabs[0]["start"], "9c1185a5c5e9fc54");
    let web = &tabs[1];
    assert_eq!(web["path"], "/var/log/web.log");
    assert_eq!(web["size"], 0);
    assert_eq!(web["start"], "cbf29ce484222325");
    assert_eq!(web["chips"][0]["text"], "error");
    assert_eq!(web["chips"][0]["color"], 0);
    assert_eq!(
        web["chips"][1],
        json!({
            "text": "user=\\d+", "exclude": true, "regex": true, "match_case": true,
            "on": false, "color": 1
        })
    );
    assert_eq!(web["in_place"], true);
    assert_eq!(web["follow"], true);
    assert_eq!(web["marks"], json!([[5, 5], [100, 180]]));
    assert_eq!(web["top"], 400);
    assert_eq!(web["lower_top"], 371);
}

#[test]
fn ac2_the_start_has_16_digits() {
    let mut session = example();
    session.tabs[0].stamp.start = 0xab;
    let value: Value = serde_json::from_str(&to_json(&session)).expect("JSON");
    assert_eq!(value["tabs"][0]["start"], "00000000000000ab");
}

#[test]
fn ac2_names_that_are_left_out() {
    let text = changed(|value| remove(value, "window"));
    let expected = Session {
        window: None,
        ..example()
    };
    assert_eq!(from_json(&text), Ok(expected), "window");

    type Change = fn(&mut TabSession);
    let of_tab: [(&str, Change); 6] = [
        ("chips", |tab| tab.chips.clear()),
        ("in_place", |tab| tab.in_place = false),
        ("follow", |tab| tab.follow = false),
        ("marks", |tab| tab.marks.clear()),
        ("top", |tab| tab.top = 1),
        ("lower_top", |tab| tab.lower_top = None),
    ];
    for (name, change) in of_tab {
        let text = changed(|value| remove(&mut value["tabs"][1], name));
        let mut expected = example();
        change(&mut expected.tabs[1]);
        assert_eq!(from_json(&text), Ok(expected), "{name}");
    }

    type ChangeChip = fn(&mut ChipSession);
    let of_chip: [(&str, ChangeChip); 4] = [
        ("exclude", |chip| chip.exclude = false),
        ("regex", |chip| chip.regex = false),
        ("match_case", |chip| chip.match_case = false),
        ("on", |chip| chip.on = true),
    ];
    for (name, change) in of_chip {
        let text = changed(|value| remove(&mut value["tabs"][1]["chips"][1], name));
        let mut expected = example();
        change(&mut expected.tabs[1].chips[1]);
        assert_eq!(from_json(&text), Ok(expected), "{name}");
    }
}

#[test]
fn ac2_unknown_names_are_passed_over() {
    let text = changed(|value| {
        value["later"] = json!({ "a": [1, 2] });
        value["window"]["later"] = json!(true);
        value["tabs"][0]["later"] = json!("text");
        value["tabs"][1]["chips"][0]["later"] = json!(null);
    });
    assert_eq!(from_json(&text), Ok(example()));
}

// AC-3

#[track_caller]
fn assert_error(text: &str) {
    let error = from_json(text).expect_err(text);
    assert!(
        error.chars().filter(|c| c.is_alphabetic()).count() > 5,
        "no text for a person: {error:?}, for {text}"
    );
}

#[test]
fn ac3_text_that_is_not_json() {
    for text in [
        "",
        " ",
        "{",
        "no json",
        "\0",
        &EXAMPLE[..EXAMPLE.len() / 2],
        &format!("{EXAMPLE}}}"),
    ] {
        assert_error(text);
    }
}

#[test]
fn ac3_another_version_or_none() {
    for version in [json!(0), json!(2), json!("1"), json!(null)] {
        assert_error(&changed(|value| value["version"] = version));
    }
    assert_error(&changed(|value| remove(value, "version")));
    assert_error("{}");
}

#[test]
fn ac3_a_tab_without_a_path() {
    for n in 0..2 {
        assert_error(&changed(|value| remove(&mut value["tabs"][n], "path")));
    }
}

#[test]
fn ac3_a_value_of_the_wrong_kind() {
    for (place, wrong) in [
        ("", json!([])),
        ("", json!(5)),
        ("/window", json!(5)),
        ("/window", json!([100, 80, 1100, 760])),
        ("/window/x", json!("100")),
        ("/front", json!("1")),
        ("/tabs", json!(5)),
        ("/tabs", json!({})),
        ("/tabs/0", json!("/var/log/app.log")),
        (
            "/tabs/0",
            json!(["/var/log/app.log", 648, "9c1185a5c5e9fc54"]),
        ),
        ("/tabs/0/path", json!(5)),
        ("/tabs/0/size", json!("648")),
        ("/tabs/0/start", json!([])),
        ("/tabs/1/chips", json!("error")),
        ("/tabs/1/chips/0", json!("error")),
        (
            "/tabs/1/chips/0",
            json!(["error", false, false, false, true, 0]),
        ),
        ("/tabs/1/chips/0/text", json!(5)),
        ("/tabs/1/chips/0/color", json!("0")),
        ("/tabs/1/chips/1/regex", json!("true")),
        ("/tabs/1/in_place", json!(1)),
        ("/tabs/1/follow", json!("yes")),
        ("/tabs/1/marks", json!(5)),
        ("/tabs/1/marks/0", json!(5)),
        ("/tabs/1/marks/0", json!(["5", "5"])),
        ("/tabs/1/top", json!("400")),
        ("/tabs/1/lower_top", json!([371])),
    ] {
        let text = changed(|value| {
            *value.pointer_mut(place).expect("a place in the example") = wrong.clone();
        });
        let error = from_json(&text);
        assert!(error.is_err(), "{wrong} at {place:?} gives {error:?}");
        assert_error(&text);
    }
}

#[test]
fn ac3_a_front_past_the_last_tab_is_the_last() {
    for front in [2, 7, u64::from(u32::MAX)] {
        let text = changed(|value| value["front"] = json!(front));
        assert_eq!(from_json(&text), Ok(example()), "front {front}");
    }
    let text = changed(|value| value["front"] = json!(0));
    assert_eq!(from_json(&text).expect("a session").front, 0);
    // Without a tab there is no last one. It is still a session.
    let text = changed(|value| {
        value["front"] = json!(7);
        value["tabs"] = json!([]);
    });
    assert_eq!(from_json(&text).expect("a session").tabs, []);
}

#[test]
fn ac3_ranges_of_marks_that_are_none_are_passed_over() {
    for (marks, expected) in [
        (json!([[9, 3]]), vec![]),
        (json!([[0, 4]]), vec![]),
        (json!([[0, 0]]), vec![]),
        (
            json!([[2, 2], [9, 3], [20, 30], [0, 4], [40, 40]]),
            vec![(2, 2), (20, 30), (40, 40)],
        ),
    ] {
        let text = changed(|value| value["tabs"][1]["marks"] = marks.clone());
        let mut session = example();
        session.tabs[1].marks = expected;
        assert_eq!(from_json(&text), Ok(session), "{marks}");
    }
}

// AC-4

/// A file of `len` bytes, all of them letters.
fn file_of(len: usize) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("make a temporary folder");
    let path = dir.path().join("a.log");
    fs::write(&path, bytes_of(len)).expect("write the test file");
    (dir, path)
}

fn bytes_of(len: usize) -> Vec<u8> {
    (0..len).map(|n| b'a' + (n % 26) as u8).collect()
}

fn append(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new().append(true).open(path).expect("open");
    file.write_all(bytes).expect("append to the test file");
}

fn write_over(path: &Path, at: u64) {
    let file = OpenOptions::new().write(true).open(path).expect("open");
    file.write_all_at(b"#", at).expect("write over a byte");
}

fn cut(path: &Path, len: u64) {
    let file = OpenOptions::new().write(true).open(path).expect("open");
    file.set_len(len).expect("cut the test file");
}

const SIZES: [usize; 6] = [1, 100, 1_023, 1_024, 1_025, 5_000];

#[test]
fn ac4_the_stamp_has_the_size_and_tells_starts_apart() {
    for len in SIZES {
        let (dir, path) = file_of(len);
        let first = stamp(&path).expect("a stamp");
        assert_eq!(first.size, len as u64);
        assert_eq!(stamp(&path).expect("a stamp"), first, "{len}: once more");
        let same = dir.path().join("same.log");
        fs::write(&same, bytes_of(len)).unwrap();
        assert_eq!(stamp(&same).expect("a stamp"), first, "{len}: a copy");
        write_over(&path, 0);
        let other = stamp(&path).expect("a stamp");
        assert_ne!(other.start, first.start, "{len}: another first byte");
    }
}

#[test]
fn ac4_a_file_that_did_not_change_is_as_it_was() {
    for len in [0, 1, 100, 1_024, 5_000] {
        let (_dir, path) = file_of(len);
        assert!(stamp(&path).unwrap().holds(&path), "{len} bytes");
    }
}

#[test]
fn ac4_a_file_that_got_lines_is_as_it_was() {
    for len in [0, 1, 100, 1_023, 1_024, 1_025, 5_000] {
        let (_dir, path) = file_of(len);
        let before = stamp(&path).unwrap();
        append(&path, b"x");
        assert!(before.holds(&path), "{len} bytes and one more");
        append(&path, &b"another line\n".repeat(500));
        assert!(before.holds(&path), "{len} bytes and many more");
    }
}

#[test]
fn ac4_a_file_that_was_cut_is_not() {
    for len in SIZES {
        let (_dir, path) = file_of(len);
        let before = stamp(&path).unwrap();
        cut(&path, len as u64 - 1);
        assert!(!before.holds(&path), "{len} bytes, cut by one");
        cut(&path, 0);
        assert!(!before.holds(&path), "{len} bytes, cut to nothing");
    }
}

#[test]
fn ac4_a_file_that_begins_otherwise_is_not() {
    for (len, at) in [
        (1, 0),
        (100, 0),
        (100, 99),
        (5_000, 0),
        (5_000, 500),
        (5_000, 1_023),
    ] {
        let (_dir, path) = file_of(len);
        let before = stamp(&path).unwrap();
        write_over(&path, at);
        assert!(!before.holds(&path), "byte {at} of {len}");
        append(&path, &[b'x'; 2_000]);
        assert!(!before.holds(&path), "byte {at} of {len}, and more lines");
    }
}

/// Nobody looks at what comes after the first 1,024 bytes.
#[test]
fn ac4_a_byte_after_the_start_is_not_seen() {
    for at in [1_024, 2_000] {
        let (_dir, path) = file_of(5_000);
        let before = stamp(&path).unwrap();
        write_over(&path, at);
        assert!(before.holds(&path), "byte {at}");
    }
}

#[test]
fn ac4_another_file_at_the_path_is_not() {
    for len in [100, 5_000] {
        let (dir, path) = file_of(len);
        let before = stamp(&path).unwrap();
        let other = dir.path().join("other.log");
        fs::write(&other, vec![b'z'; len * 2]).unwrap();
        fs::rename(&other, &path).unwrap();
        assert!(!before.holds(&path), "{len} bytes");
    }
}

#[test]
fn ac4_a_file_that_cannot_be_read_is_not() {
    use std::os::unix::fs::PermissionsExt as _;

    for len in [0, 100] {
        let (_dir, path) = file_of(len);
        let before = stamp(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(
            fs::File::open(&path).is_err(),
            "this user may read a file of the mode 000: run the tests as another one"
        );
        assert!(!before.holds(&path), "{len} bytes, no permission");
        assert!(stamp(&path).is_err(), "{len} bytes, no permission");
        fs::remove_file(&path).unwrap();
        assert!(!before.holds(&path), "{len} bytes, gone");
        assert!(stamp(&path).is_err(), "{len} bytes, gone");
    }
}
