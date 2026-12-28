//! A download that is signed and checked by Apple. Spec M8-3, AC-7 and AC-8.
//! Stand-ins sign and answer: nothing here has a certificate or talks to
//! Apple.

#![cfg(target_os = "macos")]

use std::{env, ffi::OsString, fs, process::Output};

use tempfile::TempDir;

use crate::{
    bundle_app::files_under,
    files::temp_dir,
    release_download::{FILES, Unpacked, VERSION, assert_hardened, assert_made, make_download},
    release_stand_ins::{StandIns, has, is, only, option},
};

const ID: &str = "2efe2717-52ef-43a5-96dc-0797e4ca1041";
const TICKET: &str = "the answer of Apple";

/// Signs ad hoc in place of the certificate, without a time from Apple.
const CODESIGN: &str = r#"
args=()
while [ $# -gt 0 ]; do
  case "$1" in
    --sign | -s) args+=(--sign -); shift ;;
    --sign=*) args+=(--sign -) ;;
    --timestamp) ;;
    *) args+=("$1") ;;
  esac
  shift
done
exec /usr/bin/codesign "${args[@]}"
"#;

/// Answers for `notarytool` and `stapler`. The rest, such as `actool`, is real.
/// KEPT, STATUS, ID and TICKET are filled in.
const XCRUN: &str = r#"
case "$1 ${2:-}" in
  "notarytool submit")
    for arg; do
      case "$arg" in *.zip) cp "$arg" 'KEPT' || exit 1 ;; esac
    done
    cat <<'END'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>id</key>
	<string>ID</string>
	<key>status</key>
	<string>STATUS</string>
</dict>
</plist>
END
    ;;
  "stapler staple") printf '%s' 'TICKET' >"${!#}/Contents/CodeResources" ;;
  notarytool\ * | stapler\ *) ;;
  *) exec /usr/bin/xcrun "$@" ;;
esac
"#;

struct Signed {
    stand_ins: StandIns,
    dir: TempDir,
    output: Output,
}

/// Makes a download with the certificate `Test`. Apple answers with `status`.
fn sign(status: &str, profile: Option<&str>) -> Signed {
    let stand_ins = StandIns::new();
    let kept = stand_ins.file("submitted.zip");
    stand_ins.add("codesign", CODESIGN);
    stand_ins.add(
        "xcrun",
        &XCRUN
            .replace("KEPT", kept.to_str().unwrap())
            .replace("STATUS", status)
            .replace("ID</string>", &format!("{ID}</string>"))
            .replace("TICKET", TICKET),
    );
    let mut path = OsString::from(stand_ins.bin());
    path.push(":");
    path.push(env::var_os("PATH").expect("a PATH"));
    let dir = temp_dir();
    let output = make_download(|command| {
        command.arg(VERSION).arg(dir.path());
        command.env("PATH", path).env("SIGN_AS", "Test");
        if let Some(profile) = profile {
            command.env("NOTARY_PROFILE", profile);
        }
    });
    Signed {
        stand_ins,
        dir,
        output,
    }
}

// AC-7

#[test]
fn m8_3_ac7_the_app_is_signed_with_the_certificate_and_then_sent_to_apple() {
    let signed = sign("Accepted", None);
    assert_made(&signed.output, signed.dir.path(), VERSION);
    let calls = signed.stand_ins.calls();
    let submit = only(&calls, &["xcrun", "notarytool", "submit"]);

    // The last signature is the one that counts.
    let last = calls
        .iter()
        .rposition(|call| is(call, &["codesign"]) && option(call, "--sign").is_some())
        .unwrap_or_else(|| panic!("nothing was signed: {calls:#?}"));
    let call = &calls[last];
    assert_eq!(option(call, "--sign"), Some("Test"), "{call:?}");
    assert_eq!(option(call, "--options"), Some("runtime"), "{call:?}");
    assert!(has(call, "--timestamp"), "{call:?}");
    let target = call.last().unwrap().trim_end_matches('/');
    assert!(target.ends_with("Skylog.app"), "{call:?}");
    assert!(last < submit, "signed after it was sent: {calls:#?}");

    let call = &calls[submit];
    assert_eq!(option(call, "--keychain-profile"), Some("skyed"));
    assert!(has(call, "--wait"), "does not wait: {call:?}");
    let sent = signed.stand_ins.file("submitted.zip");
    assert!(sent.is_file(), "no zip was sent: {call:?}");
    assert_hardened(&Unpacked::with_ditto(&sent).app());
}

#[test]
fn m8_3_ac7_another_profile() {
    let signed = sign("Accepted", Some("other"));
    assert_made(&signed.output, signed.dir.path(), VERSION);
    let calls = signed.stand_ins.calls();
    let call = &calls[only(&calls, &["xcrun", "notarytool", "submit"])];
    assert_eq!(option(call, "--keychain-profile"), Some("other"));
}

// AC-8

#[test]
fn m8_3_ac8_the_zip_has_the_answer_of_apple() {
    let signed = sign("Accepted", None);
    let zip = assert_made(&signed.output, signed.dir.path(), VERSION);
    let calls = signed.stand_ins.calls();
    let submit = only(&calls, &["xcrun", "notarytool", "submit"]);
    let staple = only(&calls, &["xcrun", "stapler", "staple"]);
    assert!(submit < staple, "{calls:#?}");

    let app = Unpacked::with_ditto(&zip);
    let mut expected = Vec::from(FILES);
    expected.push("Contents/CodeResources");
    expected.sort_unstable();
    assert_eq!(files_under(&app.app()), expected);
    let ticket = fs::read_to_string(app.app().join("Contents/CodeResources")).unwrap();
    assert_eq!(ticket, TICKET);
    assert_hardened(&app.app());
}

/// Asserts that the script fails when Apple answers with `status`, tells the
/// answer, and puts nothing into the app.
#[track_caller]
fn assert_refused(status: &str) {
    let signed = sign(status, None);
    let output = &signed.output;
    assert_eq!(output.status.code(), Some(1), "{status}: {output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    for text in [status, ID] {
        assert!(message.contains(text), "{status}: no {text}: {message}");
    }
    let calls = signed.stand_ins.calls();
    only(&calls, &["xcrun", "notarytool", "submit"]);
    let stapled = calls.iter().any(|call| has(call, "stapler"));
    assert!(!stapled, "{status}: {calls:#?}");
}

#[test]
fn m8_3_ac8_an_app_that_apple_refuses() {
    assert_refused("Invalid");
}

#[test]
fn m8_3_ac8_an_answer_that_is_not_there_yet() {
    assert_refused("In Progress");
}
