//! Converts between [`Record`] and MARC 21 in its XML form,
//! <https://www.loc.gov/standards/marcxml/>.

use std::fmt::Write;

use quick_xml::escape::escape;
use uuid::Uuid;

use super::{
    Contributor, Identifier, Record, Subject,
    record::{CARRIERS, ROLES, label, tidy_date},
    xml::Element,
};

const NAMESPACE: &str = "http://www.loc.gov/MARC21/slim";

/// These keep their full stop at the end of a description.
const ABBREVIATIONS: [&str; 15] = [
    "al", "aufl", "co", "corp", "dept", "ed", "eds", "etc", "inc", "jr", "ltd", "print", "rev",
    "sr", "vol",
];

/// Finds all `<record>` elements in a document, each with its original XML.
pub fn read(xml: &str) -> anyhow::Result<Vec<(Record, String)>> {
    let xml = xml.trim_start_matches('\u{feff}');
    let root = Element::parse(xml)?;
    Ok(root
        .find_all("record")
        .into_iter()
        // SRU wraps each record in another element with the same name.
        .filter(|element| element.children_named("leader").next().is_some())
        .map(|element| {
            let original = xml.get(element.span.clone()).unwrap_or_default();
            (from_element(element), original.to_owned())
        })
        .collect())
}

/// The number that identifies a record in the catalogue it came from.
pub fn control_number(xml: &str) -> String {
    Element::parse(xml).map_or_default(|record| control(&record, "001").trim().to_owned())
}

fn from_element(element: &Element) -> Record {
    let marc = Marc {
        element,
        // Descriptions that follow ISBD end each part with the punctuation of the next.
        punctuated: element
            .children_named("leader")
            .next()
            .and_then(|leader| leader.text.chars().nth(18))
            != Some('c'),
    };
    let publication = marc
        .fields(&["264"])
        .find(|field| field.attribute("ind2") == "1")
        .or_else(|| marc.fields(&["260", "264"]).next());
    let publication = |code| publication.map_or_else(String::new, |f| marc.first(f, code));

    Record {
        title: marc.without_stop(marc.joined("245", &["a", "n", "p"])),
        subtitle: marc.without_stop(marc.joined("245", &["b"])),
        contributors: marc.contributors(),
        language: marc.language(),
        summary: marc.joined("520", &["a", "b"]),
        subjects: marc.subjects(),
        lcc: marc.joined("050", &["a", "b"]),
        ddc: marc.joined("082", &["a"]).replace('/', ""),
        // Brackets mark what isn't printed in the book itself.
        responsibility: marc.without_stop(marc.joined("245", &["c"]).replace(['[', ']'], "")),
        edition: marc.without_stop(marc.joined("250", &["a", "b"])),
        publisher: publication("b"),
        place: publication("a"),
        published: tidy_date(&publication("c")),
        extent: marc.joined("300", &["a"]),
        carrier: marc.carrier(),
        series: marc
            .fields(&["490", "440", "830"])
            .next()
            .map_or_default(|field| marc.all(field, &["a", "v"]).join(" ; ")),
        identifiers: marc.identifiers(),
    }
    .cleaned()
}

struct Marc<'a> {
    element: &'a Element,
    punctuated: bool,
}

impl<'a> Marc<'a> {
    fn fields(&self, tags: &'a [&'a str]) -> impl Iterator<Item = &'a Element> {
        self.element
            .children_named("datafield")
            .filter(move |field| tags.contains(&field.attribute("tag")))
    }

    /// Subfields in the order they appear, without the punctuation between them.
    fn all(&self, field: &Element, codes: &[&str]) -> Vec<String> {
        field
            .children_named("subfield")
            .filter(|subfield| codes.contains(&subfield.attribute("code")))
            .map(|subfield| {
                let text = subfield.text.trim();
                let text = if self.punctuated {
                    text.trim_end_matches([' ', '/', ':', ';', ',', '='])
                } else {
                    text
                };
                text.to_owned()
            })
            .filter(|text| !text.is_empty())
            .collect()
    }

    fn first(&self, field: &Element, code: &str) -> String {
        self.all(field, &[code])
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    /// Removes the full stop that ends a description, but not one that belongs to initials, an
    /// abbreviation or an ellipsis.
    fn without_stop(&self, mut text: String) -> String {
        let before = text.chars().rev().nth(1);
        if self.punctuated
            && text.ends_with('.')
            && !before.is_some_and(|c| c.is_uppercase() || c == '.')
            && !text
                .trim_end_matches('.')
                .rsplit(|c: char| !c.is_alphanumeric())
                .next()
                .is_some_and(|word| ABBREVIATIONS.contains(&word.to_lowercase().as_str()))
        {
            text.pop();
        }
        text
    }

    /// Subfields of the first field with this tag.
    fn joined(&self, tag: &'a str, codes: &[&str]) -> String {
        self.element
            .children_named("datafield")
            .find(|field| field.attribute("tag") == tag)
            .map_or_default(|field| self.all(field, codes).join(" "))
    }

    fn language(&self) -> String {
        let fixed: String = control(self.element, "008")
            .chars()
            .skip(35)
            .take(3)
            .collect();
        // These mean that there isn't one language.
        if super::language::is_code(&fixed) && !["und", "mul", "zxx"].contains(&fixed.as_str()) {
            fixed
        } else {
            self.joined("041", &["a"]).chars().take(3).collect()
        }
    }

    fn carrier(&self) -> String {
        let code = self
            .fields(&["338"])
            .map(|field| self.first(field, "b"))
            .find(|code| !code.is_empty());
        code.unwrap_or_else(|| {
            let name = self.joined("338", &["a"]);
            CARRIERS
                .iter()
                .find(|(_, label)| *label == name)
                .map_or_default(|(code, _)| (*code).to_owned())
        })
    }

    fn contributors(&self) -> Vec<Contributor> {
        self.fields(&["100", "110", "111", "700", "710", "711"])
            // With a title, it is a related work and not a contributor.
            .filter(|field| self.first(field, "t").is_empty())
            .map(|field| {
                let tag = field.attribute("tag");
                // For others, the date is when a meeting was, which is part of its name.
                let person = tag.ends_with("00");
                let dates = if person {
                    self.without_stop(self.first(field, "d"))
                } else {
                    String::new()
                };
                let codes: &[_] = if person {
                    &["a", "b", "c", "q"]
                } else {
                    &["a", "b", "c", "q", "d"]
                };
                let mut name = self.all(field, codes).join(", ");
                // Otherwise, the full stop that ends the field is after the dates.
                if dates.is_empty() {
                    name = self.without_stop(name);
                }
                let named = self.first(field, "e").trim_end_matches('.').to_lowercase();
                let role = [self.first(field, "4")]
                    .into_iter()
                    // It can also be a URI that ends with the code.
                    .filter_map(|role| role.rsplit('/').next().map(str::to_owned))
                    .chain(
                        ROLES
                            .iter()
                            .filter(|(_, label)| *label == named)
                            .map(|(code, _)| (*code).to_owned()),
                    )
                    .find(|role| super::language::is_code(role));
                let default = if tag.starts_with('1') { "aut" } else { "ctb" };
                Contributor {
                    kind: match tag.get(1..) {
                        Some("10") => "organization",
                        Some("11") => "meeting",
                        _ => "person",
                    }
                    .to_owned(),
                    name,
                    dates,
                    role: role.unwrap_or_else(|| default.to_owned()),
                    uri: self.uri(field),
                    display_name: String::new(),
                }
            })
            .collect()
    }

    fn subjects(&self) -> Vec<Subject> {
        self.fields(&[
            "600", "610", "611", "630", "647", "648", "650", "651", "655",
        ])
        .map(|field| {
            let scheme = match field.attribute("ind2") {
                "0" => "lcsh".to_owned(),
                "1" => "lcshac".to_owned(),
                "2" => "mesh".to_owned(),
                "7" => self.first(field, "2"),
                _ => "local".to_owned(),
            };
            let mut term = self.all(field, &["a", "b", "c", "q", "d", "t"]).join(", ");
            for subdivision in self.all(field, &["v", "x", "y", "z"]) {
                let _ = write!(term, "--{subdivision}");
            }
            if self.punctuated {
                term.truncate(term.trim_end_matches('.').len());
            }
            Subject {
                scheme,
                term,
                uri: self.uri(field),
            }
        })
        .collect()
    }

    fn uri(&self, field: &Element) -> String {
        self.all(field, &["1", "0"])
            .into_iter()
            .find(|uri| uri.starts_with("http"))
            .unwrap_or_default()
    }

    fn identifiers(&self) -> Vec<Identifier> {
        let mut found = Vec::new();
        for field in self.fields(&["010", "020", "022", "024", "035"]) {
            let value = self.first(field, "a");
            let (scheme, value) = match field.attribute("tag") {
                "010" => ("lccn", value.as_str()),
                // Older records add a note, such as "0141439513 (pbk.)".
                "020" => ("isbn", value.split([' ', '(']).next().unwrap_or_default()),
                "022" => ("issn", value.as_str()),
                "024" => match self.first(field, "2").as_str() {
                    "doi" => ("doi", value.as_str()),
                    "openlibrary" => ("openlibrary", value.as_str()),
                    _ => continue,
                },
                _ => match value.strip_prefix("(OCoLC)") {
                    Some(number) => (
                        "oclc",
                        number.trim_start_matches(|c: char| !c.is_ascii_digit()),
                    ),
                    None => continue,
                },
            };
            found.push(Identifier {
                scheme: scheme.to_owned(),
                value: value.to_owned(),
            });
        }
        found
    }
}

fn control<'a>(record: &'a Element, tag: &str) -> &'a str {
    record
        .children_named("controlfield")
        .find(|field| field.attribute("tag") == tag)
        .map_or("", |field| &field.text)
}

/// Writes a collection of records, each with its ID as the control number.
pub fn write<'a>(records: impl IntoIterator<Item = (Uuid, &'a Record)>) -> String {
    let mut xml =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<collection xmlns=\"{NAMESPACE}\">\n");
    for (id, record) in records {
        write_record(&mut xml, id, record);
    }
    xml.push_str("</collection>\n");
    xml
}

fn write_record(xml: &mut String, id: Uuid, record: &Record) {
    // A new, monographic text in Unicode, described without ISBD punctuation.
    xml.push_str("<record>\n  <leader>     nam a22     uc 4500</leader>\n");
    let _ = writeln!(xml, "  <controlfield tag=\"001\">{id}</controlfield>");
    let year: String = record
        .published
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let year = if year.len() == 4 {
        year.as_str()
    } else {
        "uuuu"
    };
    let language = if record.language.is_empty() {
        "und"
    } else {
        &record.language
    };
    let kind = if year == "uuuu" { 'n' } else { 's' };
    let _ = writeln!(
        xml,
        "  <controlfield tag=\"008\">000000{kind}{year}    xx |||||||||||||||||{language} d</controlfield>"
    );

    write_identifiers(xml, record);
    field(xml, "050", " 4", &[("a", &record.lcc)]);
    field(xml, "082", "04", &[("a", &record.ddc)]);
    let main = record.contributors.iter().position(|c| c.role == "aut");
    for (i, contributor) in record.contributors.iter().enumerate() {
        let tag = match (main == Some(i), contributor.kind.as_str()) {
            (true, "organization") => "110",
            (true, "meeting") => "111",
            (true, _) => "100",
            (false, "organization") => "710",
            (false, "meeting") => "711",
            (false, _) => "700",
        };
        let indicators = if contributor.kind == "person" {
            "1 "
        } else {
            "2 "
        };
        field(
            xml,
            tag,
            indicators,
            &[
                ("a", &contributor.name),
                ("d", &contributor.dates),
                ("e", label(ROLES, &contributor.role)),
                ("4", &contributor.role),
                ("0", &contributor.uri),
            ],
        );
    }
    field(
        xml,
        "245",
        if main.is_some() { "10" } else { "00" },
        &[
            ("a", &record.title),
            ("b", &record.subtitle),
            ("c", &record.responsibility),
        ],
    );
    field(xml, "250", "  ", &[("a", &record.edition)]);
    field(
        xml,
        "264",
        " 1",
        &[
            ("a", &record.place),
            ("b", &record.publisher),
            ("c", &record.published),
        ],
    );
    field(xml, "300", "  ", &[("a", &record.extent)]);
    if !record.carrier.is_empty() {
        let name = label(CARRIERS, &record.carrier);
        field(
            xml,
            "338",
            "  ",
            &[("a", name), ("b", &record.carrier), ("2", "rdacarrier")],
        );
    }
    field(xml, "490", "0 ", &[("a", &record.series)]);
    field(xml, "520", "  ", &[("a", &record.summary)]);
    write_subjects(xml, record);
    xml.push_str("</record>\n");
}

fn write_identifiers(xml: &mut String, record: &Record) {
    for identifier in &record.identifiers {
        let value = identifier.value.as_str();
        match identifier.scheme.as_str() {
            "lccn" => field(xml, "010", "  ", &[("a", value)]),
            "isbn" => field(xml, "020", "  ", &[("a", value)]),
            "issn" => field(xml, "022", "  ", &[("a", value)]),
            "oclc" => field(xml, "035", "  ", &[("a", &format!("(OCoLC){value}"))]),
            scheme => field(xml, "024", "7 ", &[("a", value), ("2", scheme)]),
        }
    }
}

fn write_subjects(xml: &mut String, record: &Record) {
    for subject in &record.subjects {
        let (indicators, source) = match subject.scheme.as_str() {
            "lcsh" => (" 0", ""),
            "lcshac" => (" 1", ""),
            "mesh" => (" 2", ""),
            scheme => (" 7", scheme),
        };
        field(
            xml,
            "650",
            indicators,
            &[("a", &subject.term), ("2", source), ("0", &subject.uri)],
        );
    }
}

/// Leaves out empty subfields, and the whole field if they are all empty.
fn field(xml: &mut String, tag: &str, indicators: &str, subfields: &[(&str, &str)]) {
    if subfields.iter().all(|(_, value)| value.is_empty()) {
        return;
    }
    let (first, second) = indicators.split_at_checked(1).unwrap_or((" ", " "));
    let _ = writeln!(
        xml,
        "  <datafield tag=\"{tag}\" ind1=\"{first}\" ind2=\"{second}\">"
    );
    for (code, value) in subfields.iter().filter(|(_, value)| !value.is_empty()) {
        let _ = writeln!(
            xml,
            "    <subfield code=\"{code}\">{}</subfield>",
            escape(*value)
        );
    }
    xml.push_str("  </datafield>\n");
}

#[cfg(test)]
mod tests {
    use super::{super::record::tests::sample, *};

    const LOC: &str = include_str!("../../tests/data/loc-sru.xml");

    #[test]
    fn library_of_congress_records_are_understood() {
        let records = read(LOC).unwrap();
        assert_eq!(records.len(), 1);
        let (record, original) = &records[0];
        assert!(original.starts_with("<record xmlns="));
        assert!(original.ends_with("</record>"));
        assert_eq!(control_number(original), "13113436");

        assert_eq!(record.title, "Pride and prejudice");
        assert_eq!(record.subtitle, "");
        assert_eq!(record.language, "eng");
        assert_eq!(record.lcc, "PR4034 .P7 2003b");
        assert_eq!(record.ddc, "823.7");
        assert_eq!(record.publisher, "Penguin Books");
        assert_eq!(record.place, "London");
        assert_eq!(record.published, "2003");
        assert_eq!(record.extent, "xlii, 435 p.");
        assert_eq!(record.carrier, "nc");
        assert_eq!(record.series, "Penguin classics");
        assert_eq!(
            record.get(super::super::Field::Contributors),
            "Austen, Jane | aut |  |  | 1775-1817\nJones, Vivien | ctb |  |  | 1952-"
        );
        // The two forms of the ISBN are the same book.
        assert_eq!(
            record.get(super::super::Field::Identifiers),
            "lccn 2003265779\nisbn 9780141439518"
        );
        assert_eq!(record.subjects.len(), 9);
        assert_eq!(record.subjects[0].term, "Social classes--Fiction");
        assert_eq!(record.subjects[0].scheme, "lcsh");
        assert_eq!(
            record.subjects[8],
            Subject {
                scheme: "lcgft".to_owned(),
                term: "Fiction".to_owned(),
                uri: "https://id.loc.gov/authorities/genreForms/gf2014026339".to_owned(),
            }
        );
    }

    #[test]
    fn written_records_read_back_the_same() {
        let mut special = sample();
        special.title = "<Q&A> \"quoted\" /".to_owned();
        special.published = "ca. 1900".to_owned();
        let minimal = Record {
            title: "Untitled".to_owned(),
            ..Record::default()
        };
        let xml = write([&sample(), &special, &minimal].map(|record| (Uuid::nil(), record)));
        let read: Vec<_> = read(&xml).unwrap().into_iter().map(|(r, _)| r).collect();
        assert_eq!(read, [sample(), special, minimal]);

        // Fixed-length fields are only valid at exactly these lengths.
        let root = Element::parse(&xml).unwrap();
        for record in root.children_named("record") {
            assert_eq!(record.children[0].text.len(), 24);
            assert_eq!(control(record, "008").len(), 40);
        }
        assert_eq!(control(&root.children[0], "008").get(6..11), Some("s2003"));
        assert_eq!(control(&root.children[2], "008").get(6..11), Some("nuuuu"));
    }

    #[test]
    fn signs_of_cataloguers_are_removed() {
        let xml = r#"<record><leader>01954cam a2200469 i 4500</leader>
            <datafield tag="100"><subfield code="a">King, Martin Luther,</subfield><subfield code="c">Jr.,</subfield><subfield code="d">1929-1968,</subfield><subfield code="e">author.</subfield></datafield>
            <datafield tag="711"><subfield code="a">Meeting</subfield><subfield code="d">(2018)</subfield></datafield>
            <datafield tag="245"><subfield code="a">Title /</subfield><subfield code="c">Naty Hoffman [and three others].</subfield></datafield>
            <datafield tag="250"><subfield code="a">Fourth edition.</subfield></datafield>
            <datafield tag="264" ind2="1"><subfield code="c">[2018]</subfield></datafield></record>"#;
        let (record, _) = read(xml).unwrap().remove(0);
        assert_eq!(
            record.get(super::super::Field::Contributors),
            "King, Martin Luther, Jr. | aut |  |  | 1929-1968\nMeeting, (2018) | ctb |  | meeting"
        );
        assert_eq!(record.responsibility, "Naty Hoffman and three others");
        assert_eq!(record.edition, "Fourth edition");
        assert_eq!(record.published, "2018");

        let xml = xml
            .replace("Fourth edition.", "2nd ed.")
            .replace("[and three others].", "[et al.]");
        let (record, _) = read(&xml).unwrap().remove(0);
        assert_eq!(record.edition, "2nd ed.");
        assert_eq!(record.responsibility, "Naty Hoffman et al.");
    }

    #[test]
    fn initials_keep_their_full_stop() {
        let xml = r#"<record><leader>01954cam a2200469 a 4500</leader>
            <datafield tag="100"><subfield code="a">Tolkien, J. R. R.</subfield></datafield>
            <datafield tag="700"><subfield code="a">Smith, John.</subfield><subfield code="e">translator.</subfield></datafield>
            <datafield tag="700"><subfield code="a">Doe, Jane</subfield><subfield code="4">http://id.loc.gov/vocabulary/relators/ill</subfield></datafield>
            <datafield tag="700"><subfield code="a">Related</subfield><subfield code="t">Other work</subfield></datafield>
            <datafield tag="245"><subfield code="a">Title :</subfield><subfield code="b">more.</subfield></datafield></record>"#;
        let (record, _) = read(xml).unwrap().remove(0);
        assert_eq!(record.title, "Title");
        assert_eq!(record.subtitle, "more");
        let (record, _) = read(&xml.replace("more.", "to be ...")).unwrap().remove(0);
        assert_eq!(record.subtitle, "to be ...");
        assert_eq!(
            record.get(super::super::Field::Contributors),
            "Tolkien, J. R. R. | aut\nSmith, John | trl\nDoe, Jane | ill"
        );
    }
}
