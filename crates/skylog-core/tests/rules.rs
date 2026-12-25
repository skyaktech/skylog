//! The rules of the highlighters as text, and the pattern of a rule. Spec
//! M6-2, AC-1 to AC-5.

use proptest::prelude::*;
use serde_json::Value;
use skylog_core::filter::PatternError;
use skylog_core::rules::{MAX_RULES, Rule, RuleColor, from_json, to_json};

/// The text of AC-2.
const EXAMPLE: &str = r#"{
  "version": 1,
  "rules": [
    { "text": "ERROR", "regex": false, "match_case": true, "whole_line": true, "color": "red", "on": true },
    { "text": "user=\\d+", "regex": true, "color": "teal" }
  ]
}
"#;

/// The names of the colors in the file, in their order.
const COLORS: [(&str, RuleColor); 8] = [
    ("red", RuleColor::Red),
    ("orange", RuleColor::Orange),
    ("yellow", RuleColor::Yellow),
    ("green", RuleColor::Green),
    ("teal", RuleColor::Teal),
    ("blue", RuleColor::Blue),
    ("purple", RuleColor::Purple),
    ("pink", RuleColor::Pink),
];

fn example() -> [Rule; 2] {
    [
        Rule {
            text: "ERROR".into(),
            regex: false,
            match_case: true,
            whole_line: true,
            color: RuleColor::Red,
            on: true,
        },
        Rule {
            text: r"user=\d+".into(),
            regex: true,
            match_case: false,
            whole_line: false,
            color: RuleColor::Teal,
            on: true,
        },
    ]
}

/// A rule with only what it must have.
fn plain(text: &str) -> Rule {
    Rule {
        text: text.into(),
        regex: false,
        match_case: false,
        whole_line: false,
        color: RuleColor::Red,
        on: true,
    }
}

/// A file with these rules, which are JSON.
fn file_of(rules: &str) -> String {
    format!(r#"{{"version": 1, "rules": [{rules}]}}"#)
}

#[track_caller]
fn read(text: &str) -> Vec<Rule> {
    from_json(text).unwrap_or_else(|error| panic!("{error}, for {text}"))
}

/// Asserts that the text is refused, with a text for a person.
#[track_caller]
fn assert_refused(text: &str) {
    match from_json(text) {
        Ok(rules) => panic!("{text} gives {rules:?}"),
        Err(error) => assert!(!error.trim().is_empty(), "no reason for {text}"),
    }
}

#[test]
fn the_colors_of_the_interface() {
    assert_eq!(MAX_RULES, 32);
    assert_eq!(RuleColor::ALL, COLORS.map(|(_, color)| color));
    let names = RuleColor::ALL.map(RuleColor::name);
    assert_eq!(
        names,
        [
            "Red", "Orange", "Yellow", "Green", "Teal", "Blue", "Purple", "Pink"
        ]
    );
}

// AC-1

fn any_text() -> impl Strategy<Value = String> {
    let special = prop::sample::select(vec![
        '"', '\\', '/', '\n', '\r', '\t', '\0', '\u{8}', '\u{1b}', '\u{7f}', '\u{2028}', ' ', '{',
        'é', '日', '😀',
    ]);
    prop::collection::vec(prop_oneof![special, any::<char>()], 0..20)
        .prop_map(|chars| chars.into_iter().collect())
}

fn any_rule() -> impl Strategy<Value = Rule> {
    (
        any_text(),
        any::<[bool; 4]>(),
        prop::sample::select(RuleColor::ALL.to_vec()),
    )
        .prop_map(|(text, [regex, match_case, whole_line, on], color)| Rule {
            text,
            regex,
            match_case,
            whole_line,
            color,
            on,
        })
}

proptest! {
    #[test]
    fn ac1_what_is_written_is_read_back(
        rules in prop::collection::vec(any_rule(), 0..=MAX_RULES)
    ) {
        prop_assert_eq!(from_json(&to_json(&rules)), Ok(rules));
    }
}

#[test]
fn ac1_no_rules_and_as_many_as_there_may_be() {
    assert_eq!(from_json(&to_json(&[])), Ok(Vec::new()));
    let rules: Vec<Rule> = (0..MAX_RULES)
        .map(|n| Rule {
            color: RuleColor::ALL[n % 8],
            on: n % 3 == 0,
            ..plain(&format!("rule {n}"))
        })
        .collect();
    assert_eq!(from_json(&to_json(&rules)), Ok(rules));
}

// AC-2

#[test]
fn ac2_the_example() {
    assert_eq!(read(EXAMPLE), example());
}

/// What may be left out may be left out here too.
#[test]
fn ac2_what_is_written_has_the_form() {
    let written: Value = serde_json::from_str(&to_json(&example())).expect("JSON");
    assert_eq!(written["version"], 1);
    let rules = written["rules"].as_array().expect("a list of rules");
    assert_eq!(rules.len(), 2);
    for (found, rule) in rules.iter().zip(example()) {
        assert_eq!(found["text"], rule.text.as_str());
        let color = COLORS.iter().find(|(_, color)| *color == rule.color);
        assert_eq!(found["color"], color.expect("one of the eight").0);
        for (name, value, left_out) in [
            ("regex", rule.regex, false),
            ("match_case", rule.match_case, false),
            ("whole_line", rule.whole_line, false),
            ("on", rule.on, true),
        ] {
            let found = found.get(name).cloned().unwrap_or(left_out.into());
            assert_eq!(found, value, "{name} of {rule:?}");
        }
    }
}

#[test]
fn ac2_each_field_left_out() {
    let set = Rule {
        regex: true,
        match_case: true,
        whole_line: true,
        on: false,
        ..plain("a")
    };
    let fields = [
        r#""regex": true"#,
        r#""match_case": true"#,
        r#""whole_line": true"#,
        r#""on": false"#,
    ];
    let without = |left_out: Option<usize>| {
        let mut parts = vec![r#""text": "a""#, r#""color": "red""#];
        parts.extend(
            (0..fields.len())
                .filter(|n| Some(*n) != left_out)
                .map(|n| fields[n]),
        );
        file_of(&format!("{{{}}}", parts.join(", ")))
    };
    assert_eq!(read(&without(None)), std::slice::from_ref(&set));
    let expected = [
        Rule {
            regex: false,
            ..set.clone()
        },
        Rule {
            match_case: false,
            ..set.clone()
        },
        Rule {
            whole_line: false,
            ..set.clone()
        },
        Rule { on: true, ..set },
    ];
    for (n, expected) in expected.into_iter().enumerate() {
        assert_eq!(read(&without(Some(n))), [expected], "without {}", fields[n]);
    }
    let least = file_of(r#"{"text": "a", "color": "red"}"#);
    assert_eq!(read(&least), [plain("a")]);
}

#[test]
fn ac2_each_color() {
    for (name, color) in COLORS {
        let text = file_of(&format!(r#"{{"text": "a", "color": "{name}"}}"#));
        assert_eq!(
            read(&text),
            [Rule {
                color,
                ..plain("a")
            }],
            "{name}"
        );
    }
}

#[test]
fn ac2_unknown_names_are_passed_over() {
    let text = r#"{
        "made_by": {"name": "skylog", "list": [1, null]},
        "version": 1,
        "rules": [{"text": "a", "bold": true, "color": "red", "note": null}],
        "later": 5
    }"#;
    assert_eq!(read(text), [plain("a")]);
}

#[test]
fn ac2_an_empty_list() {
    assert_eq!(read(r#"{"version": 1, "rules": []}"#), []);
}

// AC-3

#[test]
fn ac3_text_that_is_not_json() {
    for text in ["", " ", "{", "ERROR", "{'version': 1}", "\0", "{}}"] {
        assert_refused(text);
    }
    // Every text that ends too early.
    let whole = EXAMPLE.trim_end();
    for end in 0..whole.len() {
        assert_refused(&whole[..end]);
    }
    assert_refused(&"[".repeat(100_000));
}

#[test]
fn ac3_another_version() {
    for version in ["2", "0", "17"] {
        for rules in [
            "",
            r#"{"text": "a", "color": "red"}"#,
            // What only that version knows.
            r#"{"text": "a", "color": "mauve"}"#,
        ] {
            let text = format!(r#"{{"version": {version}, "rules": [{rules}]}}"#);
            assert_eq!(
                from_json(&text),
                Err("made by another version of skylog".to_string()),
                "{text}"
            );
        }
    }
}

#[test]
fn ac3_no_version_or_one_of_the_wrong_kind() {
    assert_refused(r#"{"rules": []}"#);
    for version in [r#""1""#, "null", "true", "[1]", "1.5", "-1"] {
        assert_refused(&format!(r#"{{"version": {version}, "rules": []}}"#));
    }
}

#[test]
fn ac3_a_rule_without_what_it_must_have() {
    for rule in [
        r#"{"color": "red"}"#,
        r#"{"text": "a"}"#,
        r#"{"regex": true, "on": true}"#,
        "{}",
    ] {
        assert_refused(&file_of(rule));
        let second = format!(r#"{{"text": "a", "color": "red"}}, {rule}"#);
        assert_refused(&file_of(&second));
    }
}

#[test]
fn ac3_a_color_that_is_not_one_of_the_eight() {
    for color in ["mauve", "Red", "RED", "", " red", "#ff0000"] {
        assert_refused(&file_of(&format!(r#"{{"text": "a", "color": "{color}"}}"#)));
    }
}

#[test]
fn ac3_values_of_the_wrong_kind() {
    for text in ["[]", "null", "1", r#""rules""#] {
        assert_refused(text);
    }
    for rules in ["1", "{}", r#""a""#, "null", "[1]", "[[]]", "[null]"] {
        assert_refused(&format!(r#"{{"version": 1, "rules": {rules}}}"#));
    }
    for (name, value) in [
        ("regex", r#""yes""#),
        ("match_case", "1"),
        ("whole_line", "null"),
        ("on", "0"),
        ("on", r#""true""#),
    ] {
        let rule = format!(r#"{{"text": "a", "color": "red", "{name}": {value}}}"#);
        assert_refused(&file_of(&rule));
    }
    assert_refused(&file_of(r#"{"text": 5, "color": "red"}"#));
    assert_refused(&file_of(r#"{"text": null, "color": "red"}"#));
    assert_refused(&file_of(r#"{"text": "a", "color": 1}"#));
}

proptest! {
    #[test]
    fn ac3_no_text_makes_it_panic(text in any_text(), at in 0..EXAMPLE.len()) {
        let _ = from_json(&text);
        // The example is ASCII, so it can be cut anywhere.
        let _ = from_json(&format!("{}{text}{}", &EXAMPLE[..at], &EXAMPLE[at..]));
    }
}

// AC-4

#[test]
fn ac4_the_first_32_of_more() {
    for count in [33, 100] {
        let rules: Vec<String> = (0..count)
            .map(|n| format!(r#"{{"text": "rule {n}", "color": "red"}}"#))
            .collect();
        let expected: Vec<Rule> = (0..32).map(|n| plain(&format!("rule {n}"))).collect();
        assert_eq!(read(&file_of(&rules.join(", "))), expected, "{count} rules");
    }
}

// AC-5

#[test]
fn ac5_a_regex_that_cannot_be_used_is_kept() {
    let rule = Rule {
        regex: true,
        ..plain("(")
    };
    let text = file_of(r#"{"text": "(", "regex": true, "color": "red"}"#);
    assert_eq!(read(&text), std::slice::from_ref(&rule));
    let rules = vec![plain("a"), rule, plain("b")];
    assert_eq!(from_json(&to_json(&rules)), Ok(rules));
}

// The pattern, as the section "Acceptance criteria" says before AC-1.

#[test]
fn ac5_the_pattern_is_that_of_a_chip() {
    let is_match = |rule: &Rule, line: &str| {
        rule.pattern()
            .unwrap_or_else(|error| panic!("{rule:?}: {error}"))
            .is_match(line.as_bytes())
    };
    let text = plain("a.b ");
    assert!(is_match(&text, "xA.B x"));
    assert!(!is_match(&text, "axb x"), "a dot is a dot");
    assert!(!is_match(&text, "a.b"), "the space counts");
    let case = Rule {
        match_case: true,
        ..text.clone()
    };
    assert!(is_match(&case, "a.b x"));
    assert!(!is_match(&case, "A.b x"));
    let regex = Rule {
        regex: true,
        ..text
    };
    assert!(is_match(&regex, "AXB x"));
    assert!(!is_match(&regex, "ab x"));
    // Whether it is on has nothing to do with it.
    let off = Rule { on: false, ..regex };
    assert!(is_match(&off, "axb x"));
}

#[test]
fn ac5_why_a_pattern_cannot_be_used() {
    let unclosed = Rule {
        regex: true,
        ..plain("(")
    };
    assert_eq!(
        unclosed.pattern().err(),
        Some(PatternError::Invalid("unclosed group".into()))
    );
    assert_eq!(plain("").pattern().err(), Some(PatternError::Empty));
    assert!(plain("(").pattern().is_ok(), "as a text");
}
