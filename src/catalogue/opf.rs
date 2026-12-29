//! Reads the metadata inside EPUB files, <https://www.w3.org/TR/epub-33/#sec-pkg-metadata>.

use super::{Contributor, Identifier, Record, Subject, language, xml::Element};

/// Finds the package document's path in `META-INF/container.xml`.
pub fn package_path(container: &str) -> anyhow::Result<Option<String>> {
    let root = Element::parse(container)?;
    Ok(root
        .find_all("rootfile")
        .into_iter()
        .map(|file| file.attribute("full-path").to_owned())
        .find(|path| !path.is_empty()))
}

pub fn read(package: &str) -> anyhow::Result<Record> {
    let root = Element::parse(package)?;
    let all = |name: &str| -> Vec<&Element> {
        root.find_all(name)
            .into_iter()
            .filter(|element| !element.text.trim().is_empty())
            .collect()
    };
    let first = |name: &str| {
        all(name)
            .first()
            .map_or_default(|element| element.text.clone())
    };
    let metas = root.find_all("meta");
    // EPUB 3 describes other elements by ID, where EPUB 2 uses attributes on them.
    let refined = |element: &Element, property: &str| {
        let id = element.attribute("id");
        metas
            .iter()
            .find(|meta| {
                !id.is_empty()
                    && meta.attribute("refines").strip_prefix('#') == Some(id)
                    && meta.attribute("property") == property
            })
            .map_or_default(|meta| meta.text.trim().to_owned())
    };

    let titles = all("title");
    let title_of = |kind: &str| {
        titles
            .iter()
            .find(|title| refined(title, "title-type") == kind)
            .map(|title| title.text.clone())
    };
    let contributor = |default: &'static str| {
        let refined = &refined;
        move |element: &&Element| {
            let role = [
                refined(element, "role"),
                element.attribute("role").to_owned(),
            ]
            .into_iter()
            .find(|role| language::is_code(role));
            let sorted = [
                refined(element, "file-as"),
                element.attribute("file-as").to_owned(),
            ]
            .into_iter()
            .find(|name| !name.is_empty());
            Contributor {
                kind: "person".to_owned(),
                name: sorted.unwrap_or_else(|| element.text.clone()),
                role: role.unwrap_or_else(|| default.to_owned()),
                uri: String::new(),
            }
        }
    };
    let mut contributors: Vec<_> = all("creator").iter().map(contributor("aut")).collect();
    contributors.extend(all("contributor").iter().map(contributor("ctb")));

    Ok(Record {
        title: title_of("main").unwrap_or_else(|| first("title")),
        subtitle: title_of("subtitle").unwrap_or_default(),
        contributors,
        language: language::from_tag(&first("language")),
        summary: strip_tags(&first("description")),
        subjects: all("subject")
            .iter()
            .map(|subject| Subject {
                scheme: "local".to_owned(),
                term: subject.text.clone(),
                uri: String::new(),
            })
            .collect(),
        publisher: first("publisher"),
        published: first("date").chars().take_while(|c| *c != 'T').collect(),
        carrier: "cr".to_owned(),
        identifiers: all("identifier")
            .iter()
            .map(|identifier| {
                let text = identifier.text.trim();
                Identifier {
                    // Checked later, which drops anything that isn't one.
                    scheme: "isbn".to_owned(),
                    value: text.rsplit(':').next().unwrap_or_default().to_owned(),
                }
            })
            .collect(),
        ..Record::default()
    }
    .cleaned())
}

/// Descriptions often contain HTML.
fn strip_tags(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                text.push(' ');
            }
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{super::Field, *};

    #[test]
    fn epub_3_metadata_is_read() {
        let record = read(
            r##"<package xmlns:dc="http://purl.org/dc/elements/1.1/"><metadata>
            <dc:identifier>urn:uuid:123</dc:identifier>
            <dc:identifier>urn:isbn:9780141439518</dc:identifier>
            <dc:title id="s">A Novel</dc:title><meta refines="#s" property="title-type">subtitle</meta>
            <dc:title id="t">Pride</dc:title><meta refines="#t" property="title-type">main</meta>
            <dc:creator id="c">Jane Austen</dc:creator>
            <meta refines="#c" property="role" scheme="marc:relators">aut</meta>
            <meta refines="#c" property="file-as">Austen, Jane</meta>
            <dc:contributor>Someone Else</dc:contributor>
            <dc:language>en-GB</dc:language><dc:subject>Love</dc:subject>
            <dc:date>2003-01-30T00:00:00Z</dc:date>
            <dc:description>&lt;p&gt;Truth universally&lt;br&gt;acknowledged&lt;/p&gt;</dc:description>
            </metadata></package>"##,
        )
        .unwrap();
        assert_eq!(record.title, "Pride");
        assert_eq!(record.subtitle, "A Novel");
        assert_eq!(
            record.get(Field::Contributors),
            "Austen, Jane | aut\nSomeone Else | ctb"
        );
        assert_eq!(record.get(Field::Identifiers), "isbn 9780141439518");
        assert_eq!(record.get(Field::Subjects), "Love | local");
        assert_eq!(record.language, "eng");
        assert_eq!(record.published, "2003-01-30");
        assert_eq!(record.summary, "Truth universally acknowledged");
        assert_eq!(record.carrier, "cr");
    }

    #[test]
    fn epub_2_metadata_is_read() {
        let record = read(
            r#"<package><metadata xmlns:opf="o"><title>Emma</title>
            <creator opf:role="edt" opf:file-as="Doe, Jane">Jane Doe</creator></metadata></package>"#,
        )
        .unwrap();
        assert_eq!(record.title, "Emma");
        assert_eq!(record.get(Field::Contributors), "Doe, Jane | edt");
    }

    #[test]
    fn container_names_the_package() {
        let container =
            r#"<container><rootfiles><rootfile full-path="OEBPS/a.opf"/></rootfiles></container>"#;
        assert_eq!(
            package_path(container).unwrap().as_deref(),
            Some("OEBPS/a.opf")
        );
        assert_eq!(package_path("<container/>").unwrap(), None);
    }
}
