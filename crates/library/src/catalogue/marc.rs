//! Converts between [`Record`] and MARC 21 in its XML form,
//! <https://www.loc.gov/standards/marcxml/>.

use std::fmt::Write;

use quick_xml::escape::escape;

use super::{
    Classification, Contributor, Identifier, Provision, Record, Relation, Series, Subject,
    record::{CARRIERS, CONTENTS, RELATIONSHIPS, ROLES, label, media, primary, tidy_date},
    xml::Element,
};

const NAMESPACE: &str = "http://www.loc.gov/MARC21/slim";

/// These keep their full stop at the end of a description.
const ABBREVIATIONS: [&str; 15] = [
    "al", "aufl", "co", "corp", "dept", "ed", "eds", "etc", "inc", "jr", "ltd", "print", "rev",
    "sr", "vol",
];

/// The fields for related works that say how they are related. Others use 787.
const LINKS: [(&str, &str); 6] = [
    ("765", "translationOf"),
    ("772", "supplementTo"),
    ("773", "partOf"),
    ("775", "otherEdition"),
    ("780", "precededBy"),
    ("785", "succeededBy"),
];

/// Content types that the leader can tell, if the record doesn't
const TYPES: [(char, &str); 9] = [
    ('a', "txt"),
    ('t', "txt"),
    ('c', "ntm"),
    ('e', "cri"),
    ('g', "tdi"),
    ('i', "spw"),
    ('j', "prm"),
    ('k', "sti"),
    ('r', "tdf"),
];

/// Roles in making one edition, not the work: publisher, printer, distributor, manufacturer, binder,
/// and designers of the book, its type and its cover
const EDITION_ROLES: [&str; 8] = ["pbl", "prt", "dst", "mfr", "bnd", "bkd", "tyd", "cov"];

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
        .or_else(|| {
            marc.fields(&["260", "264"])
                .find(|field| field.attribute("ind2").trim().is_empty())
        });
    let first = |code| publication.map_or_else(String::new, |f| marc.first(f, code));
    let (contributors, edition_contributors) = marc
        .contributors()
        .into_iter()
        .partition(|c| c.primary || !EDITION_ROLES.contains(&c.role.as_str()));

    Record {
        title: marc.without_stop(marc.joined("245", &["a"])),
        subtitle: marc.without_stop(marc.joined("245", &["b"])),
        part_number: marc.without_stop(marc.joined("245", &["n"])),
        part_name: marc.without_stop(marc.joined("245", &["p"])),
        variant_titles: marc
            .fields(&["246"])
            .map(|field| marc.without_stop(marc.all(field, &["a", "b", "n", "p"]).join(" ")))
            .collect(),
        hub: marc
            .fields(&["130", "240"])
            .next()
            .map_or_default(|field| marc.without_stop(marc.all(field, &["a", "n", "p"]).join(" "))),
        contributors,
        languages: marc.languages(),
        contents: marc.contents(),
        summary: marc.joined("520", &["a", "b"]),
        subjects: marc.subjects(),
        classifications: marc.classifications(),
        relations: marc.relations(),
        // Brackets mark what isn't printed in the book itself.
        responsibility: marc.without_stop(marc.joined("245", &["c"]).replace(['[', ']'], "")),
        edition: marc.without_stop(marc.joined("250", &["a", "b"])),
        edition_contributors,
        publisher: first("b"),
        place: first("a"),
        published: tidy_date(&first("c")),
        copyright: marc
            .fields(&["264"])
            .find(|field| field.attribute("ind2") == "4")
            .map_or_default(|field| tidy_date(&marc.first(field, "c"))),
        provisions: marc.provisions(publication),
        extent: marc.joined("300", &["a"]),
        carriers: marc.codes("338", CARRIERS),
        series: marc.series(),
        identifiers: marc.identifiers(),
        ..Record::default()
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

    fn languages(&self) -> Vec<String> {
        let fixed: String = control(self.element, "008")
            .chars()
            .skip(35)
            .take(3)
            .collect();
        let others = self
            .fields(&["041"])
            .flat_map(|field| self.all(field, &["a"]));
        // Older records have several codes without spaces between them.
        let others = others.flat_map(|codes| {
            let codes: Vec<char> = codes.chars().collect();
            codes.chunks(3).map(String::from_iter).collect::<Vec<_>>()
        });
        [fixed]
            .into_iter()
            .chain(others)
            // These mean that there isn't one language.
            .filter(|code| !["und", "mul", "zxx"].contains(&code.as_str()))
            .collect()
    }

    fn contents(&self) -> Vec<String> {
        let codes = self.codes("336", CONTENTS);
        if !codes.is_empty() {
            return codes;
        }
        let kind = self
            .element
            .children_named("leader")
            .next()
            .and_then(|leader| leader.text.chars().nth(6));
        TYPES
            .iter()
            .filter(|(code, _)| Some(*code) == kind)
            .map(|(_, content)| (*content).to_owned())
            .collect()
    }

    /// The RDA codes in fields with this tag. Some only have the label.
    fn codes(&self, tag: &'a str, list: &[(&str, &str)]) -> Vec<String> {
        self.element
            .children_named("datafield")
            .filter(|field| field.attribute("tag") == tag)
            .flat_map(|field| {
                let codes = self.all(field, &["b"]);
                if !codes.is_empty() {
                    return codes;
                }
                let labels = self.all(field, &["a"]);
                list.iter()
                    .filter(|(_, label)| labels.iter().any(|name| name == label))
                    .map(|(code, _)| (*code).to_owned())
                    .collect()
            })
            .collect()
    }

    fn classifications(&self) -> Vec<Classification> {
        self.fields(&["050", "060", "080", "082", "084"])
            .map(|field| {
                let scheme = match field.attribute("tag") {
                    "050" => "lcc".to_owned(),
                    "060" => "nlm".to_owned(),
                    "080" => "udc".to_owned(),
                    "082" => "ddc".to_owned(),
                    _ => self.first(field, "2"),
                };
                let mut class = self.first(field, "a");
                if scheme == "ddc" {
                    // Shows where the number can be shortened.
                    class = class.replace('/', "");
                }
                Classification {
                    scheme,
                    class,
                    item: self.first(field, "b"),
                }
            })
            .collect()
    }

    fn provisions(&self, publication: Option<&Element>) -> Vec<Provision> {
        self.fields(&["260", "264"])
            .filter(|field| !publication.is_some_and(|first| std::ptr::eq(first, *field)))
            .filter_map(|field| {
                let kind = match field.attribute("ind2") {
                    "0" => "production",
                    "2" => "distribution",
                    "3" => "manufacture",
                    "4" => return None,
                    _ => "publication",
                };
                Some(Provision {
                    kind: kind.to_owned(),
                    place: self.first(field, "a"),
                    agent: self.first(field, "b"),
                    date: tidy_date(&self.first(field, "c")),
                })
            })
            .collect()
    }

    fn series(&self) -> Vec<Series> {
        let read = |tags: &'a [&'a str]| -> Vec<Series> {
            self.fields(tags)
                .map(|field| Series {
                    title: self.without_stop(self.all(field, &["a", "n", "p"]).join(" ")),
                    number: self.first(field, "v"),
                })
                .collect()
        };
        let printed = read(&["440", "490"]);
        // The same series again, as libraries write them.
        if printed.is_empty() {
            read(&["830"])
        } else {
            printed
        }
    }

    fn relations(&self) -> Vec<Relation> {
        let works = self
            .fields(&["700", "710", "711"])
            .filter(|field| !self.first(field, "t").is_empty())
            .map(|field| {
                let part = field.attribute("ind2") == "2";
                (if part { "hasPart" } else { "relatedTo" }, field)
            });
        let links = self
            .fields(&["765", "772", "773", "775", "780", "785", "787"])
            .map(|field| {
                let tag = field.attribute("tag");
                let code = self.first(field, "4");
                let known = LINKS
                    .iter()
                    .find(|(link, _)| *link == tag)
                    .map(|(_, relationship)| *relationship)
                    .or_else(|| {
                        let mut known = RELATIONSHIPS.iter().map(|(known, ..)| *known);
                        known.find(|known| *known == code)
                    });
                (known.unwrap_or("relatedTo"), field)
            });
        works
            .chain(links)
            .map(|(relationship, field)| {
                let name = self.all(field, &["a", "b", "c", "q", "d"]).join(", ");
                let title = self.without_stop(self.all(field, &["t", "n", "p"]).join(" "));
                let title = match name.trim_end_matches('.') {
                    "" => title,
                    // Without a title, there is nothing to call it by.
                    _ if title.is_empty() => String::new(),
                    name => format!("{name}. {title}"),
                };
                Relation {
                    relationship: relationship.to_owned(),
                    title,
                    work: None,
                }
            })
            .collect()
    }

    fn contributors(&self) -> Vec<Contributor> {
        let mut has_main = false;
        self.fields(&["100", "110", "111", "700", "710", "711"])
            // With a title, it is a related work and not a contributor.
            .filter(|field| self.first(field, "t").is_empty())
            .map(|field| {
                let tag = field.attribute("tag");
                // For others, the date is when a meeting was, which is part of its name.
                let person = tag.ends_with("00") && field.attribute("ind1") != "3";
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
                let main = tag.starts_with('1') && !has_main;
                has_main |= main;
                let default = if tag.starts_with('1') { "aut" } else { "ctb" };
                Contributor {
                    kind: agent_kind(field).to_owned(),
                    name,
                    dates,
                    role: role.unwrap_or_else(|| default.to_owned()),
                    uri: self.uri(field),
                    primary: main,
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
            let mut term = self.all(field, &["a", "b", "c", "q", "d"]).join(", ");
            let title = self.all(field, &["t", "n", "p"]).join(" ");
            if !title.is_empty() {
                term = format!("{}. {title}", term.trim_end_matches('.'));
            }
            for subdivision in self.all(field, &["v", "x", "y", "z"]) {
                let _ = write!(term, "--{subdivision}");
            }
            if self.punctuated {
                term.truncate(term.trim_end_matches('.').len());
            }
            let kind = match field.attribute("tag") {
                "600" | "610" | "611" if !self.first(field, "t").is_empty() => "title",
                "600" | "610" | "611" => agent_kind(field),
                "630" => "title",
                "648" => "time",
                "651" => "place",
                "655" => "genre",
                _ => "topic",
            };
            Subject {
                kind: kind.to_owned(),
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
            let qualifier = self.all(field, &["q"]).join(", ");
            // Numbers in $z are canceled or invalid, or in 022 $y.
            let invalid = self.all(field, &["y", "z"]).into_iter();
            let values = self.all(field, &["a"]).into_iter().take(1);
            let values = values
                .map(|value| (value, false))
                .chain(invalid.map(|value| (value, true)));
            for (value, invalid) in values {
                let mut qualifier = qualifier.clone();
                let (scheme, value) = match field.attribute("tag") {
                    "010" => ("lccn", value.as_str()),
                    // Older records add a note, such as "0141439513 (pbk.)".
                    "020" => {
                        let (number, note) = value.split_once([' ', '(']).unwrap_or((&value, ""));
                        if qualifier.is_empty() {
                            note.trim_matches(['(', ')', ' '])
                                .clone_into(&mut qualifier);
                        }
                        ("isbn", number)
                    }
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
                    qualifier,
                    invalid,
                });
            }
        }
        found
    }
}

/// What a field for a name is about. The first indicator tells families and places with a
/// government apart.
fn agent_kind(field: &Element) -> &'static str {
    let tag = field.attribute("tag");
    match (tag.get(1..), field.attribute("ind1")) {
        (Some("10"), "1") => "jurisdiction",
        (Some("10"), _) => "organization",
        (Some("11"), _) => "meeting",
        (_, "3") => "family",
        _ => "person",
    }
}

/// The opposite of [`agent_kind`]: the end of the tag, and the first indicator.
fn agent_tag(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "organization" => ("10", "2"),
        "jurisdiction" => ("10", "1"),
        "meeting" => ("11", "2"),
        "family" => ("00", "3"),
        _ => ("00", "1"),
    }
}

fn control<'a>(record: &'a Element, tag: &str) -> &'a str {
    record
        .children_named("controlfield")
        .find(|field| field.attribute("tag") == tag)
        .map_or("", |field| &field.text)
}

/// Writes a collection of records, each with its ID as the control number.
pub fn write<'a>(records: impl IntoIterator<Item = (&'a str, &'a Record)>) -> String {
    let mut xml =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<collection xmlns=\"{NAMESPACE}\">\n");
    for (id, record) in records {
        write_record(&mut xml, id, record);
    }
    xml.push_str("</collection>\n");
    xml
}

fn write_record(xml: &mut String, id: &str, record: &Record) {
    let content = record.contents.first();
    let kind = TYPES
        .iter()
        .find(|(_, code)| content.is_some_and(|content| content == code))
        .map_or('a', |(kind, _)| *kind);
    // A new monograph in Unicode, described without ISBD punctuation.
    let _ = writeln!(
        xml,
        "<record>\n  <leader>     n{kind}m a22     uc 4500</leader>"
    );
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
    let language = record.languages.first().map_or("und", String::as_str);
    let kind = if year == "uuuu" { 'n' } else { 's' };
    let _ = writeln!(
        xml,
        "  <controlfield tag=\"008\">000000{kind}{year}    xx |||||||||||||||||{language} d</controlfield>"
    );

    write_identifiers(xml, record);
    if record.languages.len() > 1 {
        let codes: Vec<_> = record.languages.iter().map(|c| ("a", c.as_str())).collect();
        field(xml, "041", "0 ", &codes);
    }
    for c in &record.classifications {
        let (tag, indicators, source) = match c.scheme.as_str() {
            "lcc" => ("050", " 4", ""),
            "nlm" => ("060", " 4", ""),
            "udc" => ("080", "  ", ""),
            "ddc" => ("082", "04", ""),
            scheme => ("084", "  ", scheme),
        };
        let values = [("a", c.class.as_str()), ("b", &c.item), ("2", source)];
        field(xml, tag, indicators, &values);
    }
    write_contributors(xml, record);
    write_titles(xml, record);
    field(xml, "250", "  ", &[("a", &record.edition)]);
    write_provisions(xml, record);
    field(xml, "300", "  ", &[("a", &record.extent)]);
    for code in &record.contents {
        let name = label(CONTENTS, code);
        let values = [("a", name), ("b", code.as_str()), ("2", "rdacontent")];
        field(xml, "336", "  ", &values);
    }
    let mut kinds: Vec<_> = record.carriers.iter().filter_map(|c| media(c)).collect();
    kinds.dedup();
    for (code, name) in kinds {
        let values = [("a", name), ("b", code), ("2", "rdamedia")];
        field(xml, "337", "  ", &values);
    }
    for code in &record.carriers {
        let name = label(CARRIERS, code);
        let values = [("a", name), ("b", code.as_str()), ("2", "rdacarrier")];
        field(xml, "338", "  ", &values);
    }
    for series in &record.series {
        let values = [("a", series.title.as_str()), ("v", &series.number)];
        field(xml, "490", "0 ", &values);
    }
    field(xml, "520", "  ", &[("a", &record.summary)]);
    write_subjects(xml, record);
    for relation in &record.relations {
        let tag = LINKS
            .iter()
            .find(|(_, relationship)| *relationship == relation.relationship)
            .map(|(tag, _)| *tag);
        let name = RELATIONSHIPS
            .iter()
            .find(|(known, ..)| *known == relation.relationship)
            .map_or("", |(_, label, _)| *label);
        let title = ("t", relation.title.as_str());
        if let Some(tag) = tag {
            field(xml, tag, "0 ", &[title]);
        } else {
            let values = [("i", name), title, ("4", &relation.relationship)];
            field(xml, "787", "08", &values);
        }
    }
    xml.push_str("</record>\n");
}

fn write_contributors(xml: &mut String, record: &Record) {
    let main = primary(&record.contributors);
    let all = record
        .contributors
        .iter()
        .chain(&record.edition_contributors);
    for (i, contributor) in all.enumerate() {
        let start = if main == Some(i) { '1' } else { '7' };
        let (end, indicator) = agent_tag(&contributor.kind);
        field(
            xml,
            &format!("{start}{end}"),
            &format!("{indicator} "),
            &[
                ("a", &contributor.name),
                ("d", &contributor.dates),
                ("e", label(ROLES, &contributor.role)),
                ("4", &contributor.role),
                ("0", &contributor.uri),
            ],
        );
    }
}

/// MARC describes an edition, so its own title comes first if it has one.
fn write_titles(xml: &mut String, record: &Record) {
    let listed = primary(&record.contributors).is_some();
    let (tag, indicators) = if listed { ("240", "10") } else { ("130", "0 ") };
    field(xml, tag, indicators, &[("a", &record.hub)]);
    let indicators = if listed { "10" } else { "00" };
    let mut variants = record.variant_titles.clone();
    if record.edition_title.is_empty() {
        field(
            xml,
            "245",
            indicators,
            &[
                ("a", &record.title),
                ("n", &record.part_number),
                ("p", &record.part_name),
                ("b", &record.subtitle),
                ("c", &record.responsibility),
            ],
        );
    } else {
        field(
            xml,
            "245",
            indicators,
            &[
                ("a", &record.edition_title),
                ("b", &record.edition_subtitle),
                ("c", &record.responsibility),
            ],
        );
        variants.insert(0, record.full_title());
    }
    for title in &variants {
        field(xml, "246", "3 ", &[("a", title)]);
    }
}

fn write_provisions(xml: &mut String, record: &Record) {
    let values = [
        ("a", record.place.as_str()),
        ("b", &record.publisher),
        ("c", &record.published),
    ];
    field(xml, "264", " 1", &values);
    for provision in &record.provisions {
        let indicators = match provision.kind.as_str() {
            "production" => " 0",
            "distribution" => " 2",
            "manufacture" => " 3",
            _ => " 1",
        };
        let values = [
            ("a", provision.place.as_str()),
            ("b", &provision.agent),
            ("c", &provision.date),
        ];
        field(xml, "264", indicators, &values);
    }
    if !record.copyright.is_empty() {
        let date = if record.copyright.starts_with(|c: char| c.is_ascii_digit()) {
            format!("©{}", record.copyright)
        } else {
            record.copyright.clone()
        };
        field(xml, "264", " 4", &[("c", &date)]);
    }
}

fn write_identifiers(xml: &mut String, record: &Record) {
    for identifier in &record.identifiers {
        let code = if identifier.invalid { "z" } else { "a" };
        let note = ("q", identifier.qualifier.as_str());
        let value = (code, identifier.value.as_str());
        match identifier.scheme.as_str() {
            "lccn" => field(xml, "010", "  ", &[value]),
            "isbn" => field(xml, "020", "  ", &[value, note]),
            "issn" => field(xml, "022", "  ", &[value]),
            "oclc" => {
                let number = format!("(OCoLC){}", identifier.value);
                field(xml, "035", "  ", &[(code, &number)]);
            }
            scheme => field(xml, "024", "7 ", &[value, note, ("2", scheme)]),
        }
    }
}

fn write_subjects(xml: &mut String, record: &Record) {
    for subject in &record.subjects {
        let (second, source) = match subject.scheme.as_str() {
            "lcsh" => ("0", ""),
            "lcshac" => ("1", ""),
            "mesh" => ("2", ""),
            scheme => ("7", scheme),
        };
        let (end, first) = match subject.kind.as_str() {
            "topic" => ("50", " "),
            "place" => ("51", " "),
            "time" => ("48", " "),
            "title" => ("30", " "),
            "genre" => ("55", " "),
            kind => agent_tag(kind),
        };
        field(
            xml,
            &format!("6{end}"),
            &format!("{first}{second}"),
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
    use super::{
        super::{Field, record::tests::sample},
        *,
    };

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
        assert_eq!(record.languages, ["eng"]);
        assert_eq!(record.contents, ["txt"]);
        assert_eq!(
            record.get(Field::Classifications),
            "lcc | PR4034 | .P7 2003b\nddc | 823.7"
        );
        assert_eq!(record.publisher, "Penguin Books");
        assert_eq!(record.place, "London");
        assert_eq!(record.published, "2003");
        assert_eq!(record.extent, "xlii, 435 p.");
        assert_eq!(record.carriers, ["nc"]);
        assert_eq!(record.get(Field::Series), "Penguin classics");
        assert_eq!(
            record.get(Field::Contributors),
            "Austen, Jane | aut |  |  | 1775-1817\nJones, Vivien | ctb |  |  | 1952-"
        );
        // The two forms of the ISBN are the same book.
        assert_eq!(
            record.get(Field::Identifiers),
            "lccn 2003265779\nisbn 9780141439518"
        );
        assert_eq!(record.subjects.len(), 9);
        assert_eq!(record.subjects[0].term, "Social classes--Fiction");
        assert_eq!(record.subjects[0].scheme, "lcsh");
        assert_eq!(record.subjects[0].kind, "topic");
        assert_eq!(record.subjects[5].kind, "place");
        assert_eq!(
            record.subjects[8],
            Subject {
                kind: "genre".to_owned(),
                scheme: "lcgft".to_owned(),
                term: "Fiction".to_owned(),
                uri: "https://id.loc.gov/authorities/genreForms/gf2014026339".to_owned(),
            }
        );
    }

    #[test]
    fn written_records_read_back_the_same() {
        // An edition's own title is written in place of the work's.
        let sample = || Record {
            edition_title: String::new(),
            edition_subtitle: String::new(),
            // MARC has no place for it.
            title_language: String::new(),
            ..sample()
        };
        let mut special = sample();
        special.title = "<Q&A> \"quoted\" /".to_owned();
        special.published = "ca. 1900".to_owned();
        let minimal = Record {
            title: "Untitled".to_owned(),
            // What a record's type means if nothing else is known.
            contents: vec!["txt".to_owned()],
            ..Record::default()
        };
        let xml = write([&sample(), &special, &minimal].map(|record| ("i1", record)));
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
    fn the_type_of_record_follows_the_content() {
        for (content, kind) in [("spw", "nim"), ("txt", "nam"), ("cop", "nam")] {
            let record = Record {
                title: "A".to_owned(),
                contents: vec![content.to_owned()],
                ..Record::default()
            };
            let xml = write([("i1", &record)]);
            assert!(xml.contains(&format!("<leader>     {kind} a22")), "{xml}");
            // As in records from before RDA.
            let xml = xml.replace("tag=\"336\"", "tag=\"999\"");
            let (read, _) = read(&xml).unwrap().remove(0);
            let expected = if kind == "nim" { "spw" } else { "txt" };
            assert_eq!(read.contents, [expected]);
        }
    }

    #[test]
    fn editions_are_written_with_their_own_title() {
        let xml = write([("i1", &sample())]);
        let (record, _) = read(&xml).unwrap().remove(0);
        assert_eq!(record.title, "Pride & prejudice");
        assert_eq!(record.subtitle, "the novel");
        assert_eq!(
            record.variant_titles[0],
            "Pride and prejudice. Volume 1, Meryton"
        );
    }

    #[test]
    fn translations_and_related_works_are_understood() {
        let xml = r#"<record><leader>01954cam a2200469 i 4500</leader>
            <controlfield tag="008">030306r20031813enk      b    000 1 eng  </controlfield>
            <datafield tag="020"><subfield code="a">0141439513 (pbk.)</subfield><subfield code="z">9780804429573</subfield></datafield>
            <datafield tag="020"><subfield code="z">123</subfield><subfield code="q">ebook</subfield></datafield>
            <datafield tag="041"><subfield code="a">engspa</subfield><subfield code="h">spa</subfield></datafield>
            <datafield tag="100" ind1="1"><subfield code="a">Goethe</subfield><subfield code="e">editor.</subfield></datafield>
            <datafield tag="110" ind1="1"><subfield code="a">France.</subfield></datafield>
            <datafield tag="240"><subfield code="a">Faust.</subfield><subfield code="n">1. Theil.</subfield><subfield code="l">English</subfield></datafield>
            <datafield tag="245"><subfield code="a">Faust.</subfield><subfield code="n">Part one,</subfield><subfield code="p">The tragedy /</subfield></datafield>
            <datafield tag="246"><subfield code="a">Doctor Faust.</subfield></datafield>
            <datafield tag="264" ind2="2"><subfield code="b">Distributor</subfield></datafield>
            <datafield tag="264" ind2="1"><subfield code="a">London :</subfield><subfield code="b">First,</subfield></datafield>
            <datafield tag="264" ind2="1"><subfield code="b">Second,</subfield></datafield>
            <datafield tag="264" ind2="4"><subfield code="c">©1999</subfield></datafield>
            <datafield tag="338"><subfield code="a">volume</subfield></datafield>
            <datafield tag="338"><subfield code="b">cd</subfield></datafield>
            <datafield tag="490"><subfield code="a">Classics ;</subfield><subfield code="v">7</subfield></datafield>
            <datafield tag="830"><subfield code="a">Classics (London)</subfield></datafield>
            <datafield tag="600" ind1="1" ind2="0"><subfield code="a">Austen, Jane.</subfield><subfield code="t">Emma.</subfield></datafield>
            <datafield tag="700" ind1="3"><subfield code="a">Goethe family.</subfield></datafield>
            <datafield tag="700" ind1="1"><subfield code="a">Printer</subfield><subfield code="4">prt</subfield></datafield>
            <datafield tag="700" ind1="1" ind2="2"><subfield code="a">Goethe.</subfield><subfield code="t">Urfaust.</subfield></datafield>
            <datafield tag="710" ind1="2" ind2=" "><subfield code="a">Society.</subfield><subfield code="t">Rules.</subfield></datafield>
            <datafield tag="780"><subfield code="t">Before</subfield></datafield>
            <datafield tag="787"><subfield code="i">Like:</subfield><subfield code="t">Other</subfield></datafield>
            <datafield tag="787"><subfield code="a">Nobody</subfield></datafield></record>"#;
        let (record, _) = read(xml).unwrap().remove(0);
        for (field, text) in [
            (Field::Title, "Faust"),
            (Field::PartNumber, "Part one"),
            (Field::PartName, "The tragedy"),
            (Field::VariantTitles, "Doctor Faust"),
            (Field::Hub, "Faust. 1. Theil"),
            (Field::Languages, "eng spa"),
            (
                Field::Contributors,
                "Goethe | edt |  |  |  | main\nFrance | aut |  | jurisdiction\n\
                 Goethe family | ctb |  | family",
            ),
            (Field::EditionContributors, "Printer | prt"),
            (Field::Publisher, "First"),
            (Field::Copyright, "1999"),
            (
                Field::Provisions,
                "distribution |  | Distributor\npublication |  | Second",
            ),
            (Field::Carriers, "nc cd"),
            (Field::Series, "Classics | 7"),
            (Field::Subjects, "Austen, Jane. Emma | lcsh |  | title"),
            (
                Field::Relations,
                "hasPart | Goethe. Urfaust\nrelatedTo | Society. Rules\nprecededBy | Before\n\
                 relatedTo | Other",
            ),
            (
                Field::Identifiers,
                "isbn 9780141439518 | pbk.\nisbn 9780804429573 |  | invalid\n\
                 isbn 123 | ebook | invalid",
            ),
        ] {
            assert_eq!(record.get(field), text, "{field:?}");
        }
        let series = xml.replace("490", "999");
        let (record, _) = read(&series).unwrap().remove(0);
        assert_eq!(record.get(Field::Series), "Classics (London)");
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
            record.get(Field::Contributors),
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
            record.get(Field::Contributors),
            "Tolkien, J. R. R. | aut\nSmith, John | trl\nDoe, Jane | ill"
        );
    }
}
