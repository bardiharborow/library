//! EPUB files are archives with a web site inside, so a lot can be hidden in them.

use std::{
    collections::HashSet,
    io::{Read, Seek, sink},
    path::Path,
};

use quick_xml::events::Event;
use zip::ZipArchive;

use super::{Report, picture};
use crate::catalogue::{opf, xml::Element};

const MAX_ENTRIES: usize = 10_000;
const MAX_EXPANDED: u64 = 2 << 30;
const MAX_RATIO: u64 = 100;
/// The largest text to look into. Books have chapters, not files with everything.
const MAX_TEXT: u64 = 32 << 20;
const MAX_COVER: u64 = 15 << 20;

/// Ways to scramble fonts, which isn't meant to lock anyone out.
const FONT_OBFUSCATION: [&str; 2] = [
    "http://www.idpf.org/2008/embedding",
    "http://ns.adobe.com/pdf/enc#RC",
];

pub fn check(file: impl Read + Seek) -> Report {
    match read(file) {
        Ok(report) => report,
        Err(problem) => Report::rejected(problem),
    }
}

fn read(mut file: impl Read + Seek) -> Result<Report, String> {
    let broken = |_| "The file is damaged, or isn’t an EPUB.".to_owned();
    let size = file
        .seek(std::io::SeekFrom::End(0))
        .map_err(|error| error.to_string())?;
    let mut archive = ZipArchive::new(file).map_err(broken)?;
    if archive.len() > MAX_ENTRIES {
        return Err(format!("The file has more than {MAX_ENTRIES} parts."));
    }
    let mut names = HashSet::new();
    let mut expanded: u64 = 0;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(broken)?;
        let name = entry.name().map_err(broken)?.into_owned();
        let unsafe_name = name.is_empty()
            || name.starts_with('/')
            || name.contains(['\\', '\0'])
            || name.get(1..2) == Some(":")
            || name.split('/').any(|part| part == "..");
        if unsafe_name || entry.is_symlink() {
            return Err("The file has parts that would be saved outside of it.".to_owned());
        }
        if entry.encrypted() {
            return Err("The file is locked with a password.".to_owned());
        }
        if !names.insert(name) {
            return Err("The file has two parts with the same name.".to_owned());
        }
        expanded = expanded.saturating_add(entry.size());
    }
    let too_large = || "The file expands to far more than its size.".to_owned();
    let limit = MAX_EXPANDED.min(size.saturating_mul(MAX_RATIO));
    if expanded > limit {
        return Err(too_large());
    }

    // Sizes that an archive states can be wrong, so this counts.
    let mut report = Report::default();
    let mut left = limit;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(broken)?;
        let name = entry.name().map_err(broken)?.to_lowercase();
        let is_page = [".xhtml", ".html", ".htm", ".svg", ".xml", ".opf", ".ncx"]
            .iter()
            .any(|end| name.ends_with(end));
        let is_style = Path::new(&name)
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("css"));
        let mut entry = entry.take(left + 1);
        let mut start = Vec::new();
        entry
            .by_ref()
            .take(1024)
            .read_to_end(&mut start)
            .map_err(|_error| "The file is damaged.".to_owned())?;
        if is_program(&start) {
            return Err(format!("The file has a program in it: {name}."));
        }
        let length = if is_page || is_style {
            entry
                .by_ref()
                .take(MAX_TEXT)
                .read_to_end(&mut start)
                .map_err(|_error| "The file is damaged.".to_owned())?;
            if is_page {
                look_for_scripts(&start, &name, &mut report);
            } else {
                look_at_style(&start, &name, &mut report);
            }
            start.len()
        } else {
            start.len()
        };
        let rest = std::io::copy(&mut entry, &mut sink())
            .map_err(|_error| "The file is damaged.".to_owned())?;
        let length = u64::try_from(length)
            .unwrap_or(u64::MAX)
            .saturating_add(rest);
        left = left.checked_sub(length).ok_or_else(too_large)?;
    }

    let mimetype = part(&mut archive, "mimetype", 100)?;
    if mimetype.trim_ascii() != b"application/epub+zip" {
        return Err("This isn’t an EPUB.".to_owned());
    }
    protection(&mut archive)?;
    let container = text(&mut archive, "META-INF/container.xml")?;
    let path = opf::package_path(&container)
        .ok()
        .flatten()
        .ok_or("The EPUB doesn’t say where its contents are.")?;
    let package = text(&mut archive, &path)?;
    structure(&package, &mut report)?;
    report.record = opf::read(&package).ok().map(|record| record.cleaned());
    if let Ok(Some(path)) = opf::cover_path(&package, &path)
        && let Ok(file) = part(&mut archive, &path, MAX_COVER)
    {
        report.picture = picture::convert(&file).ok();
    }
    Ok(report)
}

fn part(
    archive: &mut ZipArchive<impl Read + Seek>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, String> {
    let entry = archive
        .by_name(name)
        .map_err(|_error| format!("The EPUB lacks {name}."))?;
    let mut content = Vec::new();
    entry
        .take(limit)
        .read_to_end(&mut content)
        .map_err(|error| error.to_string())?;
    Ok(content)
}

fn text(archive: &mut ZipArchive<impl Read + Seek>, name: &str) -> Result<String, String> {
    let content = part(archive, name, MAX_TEXT)?;
    String::from_utf8(content).map_err(|_error| format!("{name} isn’t encoded as UTF-8."))
}

fn protection(archive: &mut ZipArchive<impl Read + Seek>) -> Result<(), String> {
    let protected = || "The EPUB has copy protection.".to_owned();
    if archive.index_for_name("META-INF/license.lcpl").is_some()
        || archive.index_for_name("META-INF/sinf.xml").is_some()
    {
        return Err(protected());
    }
    if archive.index_for_name("META-INF/encryption.xml").is_none() {
        return Ok(());
    }
    let encryption =
        Element::parse(&text(archive, "META-INF/encryption.xml")?).map_err(|_error| protected())?;
    let only_fonts = encryption.find_all("EncryptedData").iter().all(|data| {
        let methods = data.find_all("EncryptionMethod");
        !methods.is_empty()
            && methods
                .iter()
                .all(|method| FONT_OBFUSCATION.contains(&method.attribute("Algorithm")))
    });
    if only_fonts { Ok(()) } else { Err(protected()) }
}

fn structure(package: &str, report: &mut Report) -> Result<(), String> {
    let root = Element::parse(package)
        .map_err(|_error| "The EPUB’s table of contents can’t be read.".to_owned())?;
    let items = root.find_all("item");
    let listed: HashSet<&str> = items.iter().map(|item| item.attribute("id")).collect();
    let pages = root.find_all("itemref");
    if pages.is_empty()
        || pages
            .iter()
            .any(|page| !listed.contains(page.attribute("idref")))
    {
        return Err("The EPUB has no pages, or some are missing.".to_owned());
    }
    for item in items {
        let properties: HashSet<&str> = item.attribute("properties").split_whitespace().collect();
        if properties.contains("scripted") {
            report.warn("The book has scripts.");
        }
        if properties.contains("remote-resources") || is_remote(item.attribute("href")) {
            report.warn("The book loads things from the internet.");
        }
    }
    Ok(())
}

fn is_remote(address: &str) -> bool {
    let address = address.trim().to_ascii_lowercase();
    ["http:", "https:", "ftp:", "//"]
        .iter()
        .any(|start| address.starts_with(start))
}

fn look_for_scripts(content: &[u8], name: &str, report: &mut Report) {
    let mut reader = quick_xml::Reader::from_reader(content);
    reader.config_mut().check_end_names = false;
    let mut buffer = Vec::new();
    loop {
        let element = match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(element) | Event::Empty(element)) => element,
            Ok(Event::Eof) => return,
            Ok(_) => continue,
            Err(_) => {
                report.warn(format!(
                    "{name} isn’t well-formed, so it can’t be checked for scripts."
                ));
                return;
            }
        };
        let tag = element.local_name().as_ref().to_ascii_lowercase();
        if tag == "script" {
            report.warn("The book has scripts.");
        }
        for attribute in element.html_attributes().with_checks(false) {
            let Ok(attribute) = attribute else {
                report.warn(format!(
                    "{name} isn’t well-formed, so it can’t be checked for scripts."
                ));
                break;
            };
            let key = attribute.key.local_name().as_ref().to_ascii_lowercase();
            let value = quick_xml::escape::unescape(&attribute.value)
                .map(|value| value.trim().to_ascii_lowercase());
            let value = value.unwrap_or_default();
            if key.starts_with("on") && key.len() > 3 || value.starts_with("javascript:") {
                report.warn("The book has scripts.");
            }
            let loads = match key.as_str() {
                "src" | "poster" | "data" | "srcset" => true,
                "href" => !matches!(tag.as_str(), "a" | "area" | "base" | "reference"),
                _ => false,
            };
            if loads && is_remote(&value) {
                report.warn("The book loads things from the internet.");
            }
        }
        buffer.clear();
    }
}

fn look_at_style(content: &[u8], name: &str, report: &mut Report) {
    let style: String = String::from_utf8_lossy(content)
        .to_ascii_lowercase()
        .replace([' ', '"', '\'', '\n', '\r', '\t'], "");
    // A backslash can hide any letter.
    let imports_remote = ["url(http", "url(//", "url(ftp", "@importhttp", "@import//"]
        .iter()
        .any(|load| style.contains(load));
    if imports_remote {
        report.warn("The book loads things from the internet.");
    } else if style.contains("url(\\") || style.contains("@\\") {
        report.warn(format!("{name} hides what it loads."));
    }
}

/// Whether this is how a program for Windows, Linux or macOS starts.
fn is_program(start: &[u8]) -> bool {
    let binary = start.contains(&0);
    start.starts_with(b"\x7fELF")
        || start.starts_with(b"#!/")
        || (start.starts_with(b"MZ") && binary)
        || [
            [0xfe, 0xed, 0xfa, 0xce],
            [0xfe, 0xed, 0xfa, 0xcf],
            [0xce, 0xfa, 0xed, 0xfe],
            [0xcf, 0xfa, 0xed, 0xfe],
        ]
        .iter()
        .any(|magic| start.starts_with(magic))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::samples::epub;

    fn look(extra: &[(&str, &[u8])]) -> Report {
        check(Cursor::new(epub("Emma", "en", extra)))
    }

    #[test]
    fn ordinary_books_pass() {
        let report = look(&[]);
        assert_eq!(
            (report.problem.as_str(), report.warnings.len()),
            ("", 0),
            "{report:?}"
        );
        let record = report.record.unwrap();
        assert_eq!(
            (record.title.as_str(), record.languages.as_slice()),
            ("Emma", &["eng".to_owned()][..])
        );
    }

    #[test]
    fn dangerous_archives_are_rejected() {
        let zeros = vec![0; 3 << 20];
        let locked: &[u8] = br#"<encryption xmlns="urn:x"><EncryptedData><EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes256-cbc"/></EncryptedData></encryption>"#;
        for (name, content) in [
            ("../evil", &b"x"[..]),
            ("/etc/evil", b"x"),
            ("a\\..\\evil", b"x"),
            ("bomb", &zeros),
            ("font.otf", b"MZ\x90\0"),
            ("run", b"\x7fELF\x02"),
            ("mimetype", b"application/zip"),
            ("META-INF/container.xml", b"<container/>"),
            ("META-INF/encryption.xml", locked),
            ("META-INF/license.lcpl", b"{}"),
        ] {
            assert!(!look(&[(name, content)]).problem.is_empty(), "{name}");
        }
        assert!(!check(Cursor::new(b"%PDF-1.7".to_vec())).problem.is_empty());
        let mut cut = epub("Emma", "en", &[]);
        cut.truncate(cut.len() / 2);
        assert!(!check(Cursor::new(cut)).problem.is_empty());
    }

    #[test]
    fn scrambled_fonts_are_fine() {
        let fonts: &[u8] = br#"<encryption xmlns="urn:x"><EncryptedData><EncryptionMethod Algorithm="http://www.idpf.org/2008/embedding"/></EncryptedData></encryption>"#;
        assert_eq!(look(&[("META-INF/encryption.xml", fonts)]).problem, "");
    }

    #[test]
    fn active_content_is_noticed() {
        for (name, content) in [
            ("b.xhtml", "<html><script>1</script></html>"),
            ("b.xhtml", "<html><body onload='x()'/></html>"),
            ("b.xhtml", "<html><a href=' JavaScript:x()'/></html>"),
            ("b.xhtml", "<html><a href='java&#115;cript:x()'/></html>"),
            (
                "b.xhtml",
                "<html><img src='https://example.com/x.png'/></html>",
            ),
            (
                "b.svg",
                "<svg xmlns:x='y'><image x:href='//example.com/x.png'/></svg>",
            ),
            ("b.css", "@import 'http://example.com/x.css';"),
            ("b.css", "p { background: url( \"https://example.com\" ) }"),
            ("b.html", "<html <<"),
        ] {
            let report = look(&[(name, content.as_bytes())]);
            assert_eq!(
                (report.problem.as_str(), report.warnings.len()),
                ("", 1),
                "{content} {report:?}"
            );
        }
    }
}
