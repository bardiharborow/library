//! Small files to try things with. Also used by the tests inside the library.

#![allow(dead_code, reason = "not every test needs every file")]

use std::{fmt::Write as _, io::Write};

/// A small book.
pub fn epub(title: &str, language: &str, extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let container = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let package = format!(
        r#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="{dc}"><dc:identifier id="id">urn:x</dc:identifier><dc:title>{title}</dc:title><dc:language>{language}</dc:language></metadata><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#,
        dc = "http://purl.org/dc/elements/1.1/",
    );
    let page = format!(
        r#"<html xmlns="{}"><body><p>{title}</p><a href="http://example.com/">x</a></body></html>"#,
        "http://www.w3.org/1999/xhtml"
    );
    let parts: [(&str, &[u8]); 4] = [
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", container.as_bytes()),
        ("book.opf", package.as_bytes()),
        ("a.xhtml", page.as_bytes()),
    ];
    let options = zip::write::SimpleFileOptions::default();
    for (name, content) in parts
        .iter()
        .filter(|(name, _)| !extra.iter().any(|(other, _)| other == name))
        .chain(extra)
    {
        writer.start_file(*name, options).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// A PDF with one empty page. `catalog` goes into its root.
pub fn pdf(catalog: &str) -> Vec<u8> {
    let objects = [
        format!("<</Type/Catalog/Pages 2 0 R{catalog}>>"),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_owned(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 10 10]>>".to_owned(),
    ];
    let mut file = "%PDF-1.7\n".to_owned();
    let mut table = "xref\n0 4\n0000000000 65535 f \n".to_owned();
    for (index, object) in objects.iter().enumerate() {
        writeln!(table, "{:010} 00000 n ", file.len()).unwrap();
        write!(file, "{} 0 obj\n{object}\nendobj\n", index + 1).unwrap();
    }
    let start = file.len();
    write!(
        file,
        "{table}trailer\n<</Size 4/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n"
    )
    .unwrap();
    file.into_bytes()
}
