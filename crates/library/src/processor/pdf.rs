//! PDF files can run scripts, start programs and carry other files.

use std::path::Path;

use lopdf::{Dictionary, Document, Object};

use super::Report;

/// Actions that do more than show another page
const ACTIONS: [&[u8]; 5] = [
    b"JavaScript",
    b"Launch",
    b"SubmitForm",
    b"ImportData",
    b"Rendition",
];

pub fn check(file: &Path) -> Report {
    let document = match Document::load(file) {
        Ok(document) => document,
        Err(
            lopdf::Error::InvalidPassword
            | lopdf::Error::Decryption(_)
            | lopdf::Error::AlreadyEncrypted,
        ) => {
            return Report::rejected("The PDF is encrypted.");
        }
        Err(_) => return Report::rejected("The file is damaged, or isn’t a PDF."),
    };
    if document.was_encrypted() || document.is_encrypted() {
        return Report::rejected("The PDF is encrypted.");
    }
    if document.get_pages().is_empty() {
        return Report::rejected("The PDF has no pages.");
    }
    let mut report = Report::default();
    let mut next: Vec<&Object> = document.objects.values().collect();
    while let Some(object) = next.pop() {
        match object {
            Object::Array(items) => next.extend(items),
            Object::Dictionary(dictionary) => {
                look_at(dictionary, &mut report);
                next.extend(dictionary.iter().map(|(_, value)| value));
            }
            Object::Stream(stream) => {
                look_at(&stream.dict, &mut report);
                next.extend(stream.dict.iter().map(|(_, value)| value));
            }
            _ => {}
        }
    }
    report
}

fn look_at(dictionary: &Dictionary, report: &mut Report) {
    let name = |key: &[u8]| {
        dictionary
            .get(key)
            .ok()
            .and_then(|value| value.as_name().ok())
    };
    if dictionary.has(b"JS") || name(b"S") == Some(b"JavaScript") {
        report.warn("The PDF has scripts.");
    } else if name(b"S").is_some_and(|action| ACTIONS.contains(&action)) {
        report.warn("The PDF can start programs or send data.");
    }
    if dictionary.has(b"XFA") {
        report.warn("The PDF has an active form.");
    }
    if dictionary.has(b"EmbeddedFiles") || name(b"Type") == Some(b"EmbeddedFile") {
        report.warn("The PDF has other files in it.");
    }
    if name(b"Subtype") == Some(b"RichMedia") {
        report.warn("The PDF has active media.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samples::pdf;

    fn look(content: &[u8]) -> Report {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), content).unwrap();
        check(file.path())
    }

    #[test]
    fn active_content_is_noticed() {
        let plain = look(&pdf(""));
        assert_eq!(
            (plain.problem.as_str(), plain.warnings.len()),
            ("", 0),
            "{plain:?}"
        );
        for active in [
            "/OpenAction<</S/JavaScript/JS(app.alert(1))>>",
            "/OpenAction<</S/Java#53cript/#4aS(x)>>",
            "/OpenAction<</S/Launch/F(calc.exe)>>",
            "/Names<</EmbeddedFiles<</Names[]>>>>",
            "/AcroForm<</XFA[]>>",
        ] {
            let report = look(&pdf(active));
            assert_eq!(
                (report.problem.as_str(), report.warnings.len()),
                ("", 1),
                "{active} {report:?}"
            );
        }
        let link = look(&pdf("/X<</S/URI/URI(http://example.com)>>"));
        assert!(link.warnings.is_empty());
    }

    #[test]
    fn broken_files_are_rejected() {
        for bad in [&b""[..], b"%PDF-1.7\n", b"PK\x03\x04", b"<html>"] {
            assert!(!look(bad).problem.is_empty());
        }
    }
}
