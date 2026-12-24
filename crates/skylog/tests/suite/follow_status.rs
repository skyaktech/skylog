//! The right text for a file that is not at its path. Spec M5-3, AC-26.

use std::io::ErrorKind;

use skylog::status::file_status;
use skylog_core::file::Status;

#[test]
fn ac26_the_text_for_each_status() {
    for (status, text) in [
        (Status::Followed, None),
        (Status::Missing, Some("File is gone")),
        (Status::NotAFile, Some("Not a file any more")),
        (Status::Utf16, Some("New file is UTF-16")),
        (
            Status::Unreadable(ErrorKind::PermissionDenied),
            Some("New file: no permission"),
        ),
        (
            Status::Unreadable(ErrorKind::Other),
            Some("New file cannot be read"),
        ),
        (
            Status::Unreadable(ErrorKind::InvalidInput),
            Some("New file cannot be read"),
        ),
    ] {
        assert_eq!(file_status(status), text, "for {status:?}");
    }
}
