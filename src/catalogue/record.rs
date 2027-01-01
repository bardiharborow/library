//! One publication and the work it contains, in the form shared by the database, web forms, MARC
//! and metadata sources.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::language;

/// Empty text means unknown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub title: String,
    pub subtitle: String,
    pub contributors: Vec<Contributor>,
    /// An ISO 639-2 code
    pub language: String,
    pub summary: String,
    pub subjects: Vec<Subject>,
    pub lcc: String,
    pub ddc: String,

    pub responsibility: String,
    pub edition: String,
    pub publisher: String,
    pub place: String,
    pub published: String,
    pub extent: String,
    /// An RDA carrier type code, see [`CARRIERS`]
    pub carrier: String,
    pub series: String,
    pub identifiers: Vec<Identifier>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Contributor {
    /// `person`, `organization` or `meeting`
    pub kind: String,
    /// Without the dates
    pub name: String,
    /// When a person lived, such as `1775-1817`. Libraries use it to tell apart people with the
    /// same name.
    #[serde(default)]
    pub dates: String,
    /// A MARC relator code
    pub role: String,
    pub uri: String,
    /// The name to show, such as `Jane Austen`. Only known for records from the database, and
    /// ignored when saving them.
    #[serde(skip)]
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Subject {
    /// A MARC subject source code
    pub scheme: String,
    pub term: String,
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Identifier {
    pub scheme: String,
    pub value: String,
}

/// A record from a metadata source, with the original it was made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// Such as `loc`
    pub source: String,
    /// Identifies the original within the source
    pub key: String,
    /// `marcxml`, `json` or `opf`
    pub format: String,
    pub original: String,
    pub record: Record,
}

/// The parts of a [`Record`] that can be edited and merged separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Title,
    Subtitle,
    Contributors,
    Language,
    Summary,
    Subjects,
    Lcc,
    Ddc,
    Responsibility,
    Edition,
    Publisher,
    Place,
    Published,
    Extent,
    Carrier,
    Series,
    Identifiers,
}

/// Common RDA carrier types, from <https://id.loc.gov/vocabulary/carriers>.
pub const CARRIERS: &[(&str, &str)] = &[
    ("nc", "volume"),
    ("cr", "online resource"),
    ("sd", "audio disc"),
    ("ss", "audiocassette"),
    ("vd", "videodisc"),
    ("vf", "videocassette"),
    ("cd", "computer disc"),
    ("nb", "sheet"),
    ("no", "card"),
    ("nr", "object"),
    ("he", "microfiche"),
    ("hd", "microfilm reel"),
];

/// Common MARC relator codes, from <https://id.loc.gov/vocabulary/relators>.
pub const ROLES: &[(&str, &str)] = &[
    ("aut", "author"),
    ("edt", "editor"),
    ("trl", "translator"),
    ("ill", "illustrator"),
    ("aui", "author of introduction"),
    ("ctb", "contributor"),
    ("cmp", "composer"),
    ("prf", "performer"),
    ("nrt", "narrator"),
    ("drt", "director"),
    ("pht", "photographer"),
    ("com", "compiler"),
    ("cre", "creator"),
    ("pbl", "publisher"),
];

const KINDS: [&str; 3] = ["person", "organization", "meeting"];
const IDENTIFIER_SCHEMES: [&str; 6] = ["isbn", "issn", "lccn", "oclc", "doi", "openlibrary"];

impl Field {
    pub const WORK: [Self; 8] = [
        Self::Title,
        Self::Subtitle,
        Self::Contributors,
        Self::Language,
        Self::Summary,
        Self::Subjects,
        Self::Lcc,
        Self::Ddc,
    ];
    pub const INSTANCE: [Self; 9] = [
        Self::Responsibility,
        Self::Edition,
        Self::Publisher,
        Self::Place,
        Self::Published,
        Self::Extent,
        Self::Carrier,
        Self::Series,
        Self::Identifiers,
    ];

    pub fn all() -> impl Iterator<Item = Self> {
        Self::WORK.into_iter().chain(Self::INSTANCE)
    }

    /// The name in forms and in the `sources` columns.
    pub fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Subtitle => "subtitle",
            Self::Contributors => "contributors",
            Self::Language => "language",
            Self::Summary => "summary",
            Self::Subjects => "subjects",
            Self::Lcc => "lcc",
            Self::Ddc => "ddc",
            Self::Responsibility => "responsibility",
            Self::Edition => "edition",
            Self::Publisher => "publisher",
            Self::Place => "place",
            Self::Published => "published",
            Self::Extent => "extent",
            Self::Carrier => "carrier",
            Self::Series => "series",
            Self::Identifiers => "identifiers",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Subtitle => "Subtitle",
            Self::Contributors => "Contributors",
            Self::Language => "Language",
            Self::Summary => "Summary",
            Self::Subjects => "Subjects",
            Self::Lcc => "Library of Congress class",
            Self::Ddc => "Dewey class",
            Self::Responsibility => "Statement of responsibility",
            Self::Edition => "Edition",
            Self::Publisher => "Publisher",
            Self::Place => "Place of publication",
            Self::Published => "Date of publication",
            Self::Extent => "Extent",
            Self::Carrier => "Carrier type",
            Self::Series => "Series",
            Self::Identifiers => "Identifiers",
        }
    }

    /// Explains the format of fields that need it.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Contributors => {
                "One per line: name | role | URI | kind | dates. Only the name is required. The \
                 role is a MARC relator code, such as aut, edt, trl or ill. The kind is person, \
                 organization or meeting. The dates are when a person lived, such as 1775-1817."
            }
            Self::Language => "A three-letter ISO 639-2 code, such as eng.",
            Self::Subjects => {
                "One per line: term | scheme | URI. Only the term is required. The scheme is a \
                 MARC source code, such as lcsh."
            }
            Self::Extent => "Such as 435 pages.",
            Self::Identifiers => {
                "One per line: scheme value. Schemes are isbn, issn, lccn, oclc, doi and \
                 openlibrary."
            }
            _ => "",
        }
    }

    pub fn multiline(self) -> bool {
        matches!(
            self,
            Self::Contributors | Self::Summary | Self::Subjects | Self::Identifiers
        )
    }
}

impl Record {
    /// A field as text, in the format that [`Self::set`] reads.
    pub fn get(&self, field: Field) -> String {
        match field {
            Field::Contributors => lines(&self.contributors, |c| {
                join(&[
                    &c.name,
                    &c.role,
                    &c.uri,
                    if c.kind == "person" { "" } else { &c.kind },
                    &c.dates,
                ])
            }),
            Field::Subjects => lines(&self.subjects, |s| join(&[&s.term, &s.scheme, &s.uri])),
            Field::Identifiers => lines(&self.identifiers, |i| format!("{} {}", i.scheme, i.value)),
            _ => self.text(field).cloned().unwrap_or_default(),
        }
    }

    /// Reads a field from text. The error is written for whoever typed it.
    pub fn set(&mut self, field: Field, text: &str) -> Result<(), String> {
        let text = clean(text, field.multiline());
        match field {
            Field::Contributors => self.contributors = parse_lines(&text, parse_contributor)?,
            Field::Subjects => self.subjects = parse_lines(&text, parse_subject)?,
            Field::Identifiers => self.identifiers = parse_lines(&text, parse_identifier)?,
            Field::Title if text.is_empty() => return Err("Enter a title.".to_owned()),
            Field::Language if !text.is_empty() && !language::is_code(&text) => {
                return Err(format!(
                    "“{text}” is not a three-letter language code, such as eng."
                ));
            }
            Field::Carrier
                if !text.is_empty() && !CARRIERS.iter().any(|(code, _)| *code == text) =>
            {
                return Err(format!("“{text}” is not a known carrier type."));
            }
            _ => {
                if let Some(value) = self.text_mut(field) {
                    *value = text;
                }
            }
        }
        Ok(())
    }

    pub fn copy(&mut self, field: Field, from: &Self) {
        match field {
            Field::Contributors => self.contributors.clone_from(&from.contributors),
            Field::Subjects => self.subjects.clone_from(&from.subjects),
            Field::Identifiers => self.identifiers.clone_from(&from.identifiers),
            _ => {
                if let (Some(to), Some(from)) = (self.text_mut(field), from.text(field)) {
                    to.clone_from(from);
                }
            }
        }
    }

    /// Makes data from outside safe to store, dropping anything that [`Self::set`] would reject.
    #[must_use]
    pub fn cleaned(&self) -> Self {
        let mut cleaned = Self::default();
        for field in Field::all() {
            // Each line separately, so that one bad identifier doesn't lose the others.
            if matches!(
                field,
                Field::Contributors | Field::Subjects | Field::Identifiers
            ) {
                let text = self.get(field);
                let good: Vec<_> = text
                    .lines()
                    .filter(|line| Self::default().set(field, line).is_ok())
                    .collect();
                let _ = cleaned.set(field, &good.join("\n"));
            } else {
                let _ = cleaned.set(field, &self.get(field));
            }
        }
        cleaned
    }

    pub fn identifier(&self, scheme: &str) -> Option<&str> {
        self.identifiers
            .iter()
            .find(|identifier| identifier.scheme == scheme)
            .map(|identifier| identifier.value.as_str())
    }

    fn text(&self, field: Field) -> Option<&String> {
        Some(match field {
            Field::Title => &self.title,
            Field::Subtitle => &self.subtitle,
            Field::Language => &self.language,
            Field::Summary => &self.summary,
            Field::Lcc => &self.lcc,
            Field::Ddc => &self.ddc,
            Field::Responsibility => &self.responsibility,
            Field::Edition => &self.edition,
            Field::Publisher => &self.publisher,
            Field::Place => &self.place,
            Field::Published => &self.published,
            Field::Extent => &self.extent,
            Field::Carrier => &self.carrier,
            Field::Series => &self.series,
            Field::Contributors | Field::Subjects | Field::Identifiers => return None,
        })
    }

    fn text_mut(&mut self, field: Field) -> Option<&mut String> {
        Some(match field {
            Field::Title => &mut self.title,
            Field::Subtitle => &mut self.subtitle,
            Field::Language => &mut self.language,
            Field::Summary => &mut self.summary,
            Field::Lcc => &mut self.lcc,
            Field::Ddc => &mut self.ddc,
            Field::Responsibility => &mut self.responsibility,
            Field::Edition => &mut self.edition,
            Field::Publisher => &mut self.publisher,
            Field::Place => &mut self.place,
            Field::Published => &mut self.published,
            Field::Extent => &mut self.extent,
            Field::Carrier => &mut self.carrier,
            Field::Series => &mut self.series,
            Field::Contributors | Field::Subjects | Field::Identifiers => return None,
        })
    }
}

impl Contributor {
    pub fn role_label(&self) -> &str {
        label(ROLES, &self.role)
    }

    pub fn display_name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.name
        } else {
            &self.display_name
        }
    }

    /// The name with the dates, which identifies someone.
    pub fn heading(&self) -> String {
        super::agents::with_dates(&self.name, &self.dates)
    }
}

/// The label for a code, or the code itself if it isn't in the list.
pub fn label<'a>(list: &[(&str, &'static str)], code: &'a str) -> &'a str {
    list.iter()
        .find(|(known, _)| *known == code)
        .map_or(code, |(_, label)| label)
}

/// Converts an ISBN to its 13-digit form without hyphens, if its check digit is right.
pub fn normalize_isbn(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .filter(|c| !matches!(c, '-' | ' ' | '\u{2010}'..='\u{2015}'))
        .collect();
    let digits: Vec<u32> = text
        .char_indices()
        .map(|(i, c)| match c {
            // Only as the check digit of the 10-digit form.
            'X' | 'x' if i == 9 && text.len() == 10 => Some(10),
            _ => c.to_digit(10),
        })
        .collect::<Option<_>>()?;
    match digits.len() {
        10 => {
            let sum: u32 = digits.iter().zip((1..=10).rev()).map(|(d, w)| d * w).sum();
            let body = text.get(..9)?;
            sum.is_multiple_of(11).then(|| {
                let start = format!("978{body}");
                let check = isbn13_check(start.chars().filter_map(|c| c.to_digit(10)));
                format!("{start}{check}")
            })
        }
        13 if text.starts_with("978") || text.starts_with("979") => {
            let check = isbn13_check(digits.iter().copied().take(12));
            (digits.last() == Some(&check)).then_some(text)
        }
        _ => None,
    }
}

fn isbn13_check(digits: impl Iterator<Item = u32>) -> u32 {
    let sum: u32 = digits
        .zip([1, 3].into_iter().cycle())
        .map(|(d, w)| d * w)
        .sum();
    (10 - sum % 10) % 10
}

/// The last character of the 10-digit form, from the nine digits before it.
pub fn isbn10_check(body: &str) -> String {
    let digits = body.chars().filter_map(|c| c.to_digit(10));
    let sum: u32 = digits.zip((2..=10).rev()).map(|(d, w)| d * w).sum();
    match (11 - sum % 11) % 11 {
        10 => "X".to_owned(),
        check => check.to_string(),
    }
}

/// Normalises an LCCN as described at <https://www.loc.gov/marc/lccn-namespace.html>.
pub fn normalize_lccn(text: &str) -> Option<String> {
    let text: String = text.split('/').next()?.split_whitespace().collect();
    let lccn = match text.split_once('-') {
        Some((year, serial)) if serial.len() <= 6 => format!("{year}{serial:0>6}"),
        Some(_) => return None,
        None => text,
    };
    ((8..=12).contains(&lccn.len()) && lccn.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then_some(lccn)
}

/// Removes the signs that cataloguers add to a date, such as in `[2018]` and `c2003`.
pub fn tidy_date(text: &str) -> String {
    let text = text.replace(['[', ']'], "");
    let text = text.trim().trim_end_matches('.');
    text.strip_prefix(['c', 'p', '©', '℗'])
        .map(str::trim_start)
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(text)
        .to_owned()
}

/// Removes characters that Postgres rejects or that would break lines, and extra white space.
pub fn clean(text: &str, multiline: bool) -> String {
    let words = |line: &str| {
        line.split(|c: char| c.is_whitespace() || c.is_control())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    if multiline {
        text.lines()
            .map(words)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        words(text)
    }
}

fn lines<T>(values: &[T], format: impl Fn(&T) -> String) -> String {
    values.iter().map(format).collect::<Vec<_>>().join("\n")
}

/// Leaves out empty parts at the end.
fn join(parts: &[&str]) -> String {
    let used = parts
        .iter()
        .rposition(|part| !part.is_empty())
        .map_or(0, |last| last + 1);
    // The separator can't be escaped, so it mustn't appear in a part.
    let parts: Vec<_> = parts
        .iter()
        .take(used)
        .map(|part| part.replace('|', "/"))
        .collect();
    parts.join(" | ")
}

fn parse_lines<T: Clone + Eq + std::hash::Hash>(
    text: &str,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let mut seen = HashSet::new();
    let mut values = Vec::new();
    for line in text.lines() {
        let value = parse(line)?;
        if seen.insert(value.clone()) {
            values.push(value);
        }
    }
    Ok(values)
}

fn parse_contributor(line: &str) -> Result<Contributor, String> {
    let mut parts = line.split('|').map(str::trim);
    let mut next = || parts.next().unwrap_or_default().to_owned();
    let (name, mut role, uri, mut kind, dates) = (next(), next(), next(), next(), next());
    if name.is_empty() {
        return Err(format!("“{line}” has no name."));
    }
    if role.is_empty() {
        "aut".clone_into(&mut role);
    }
    if !language::is_code(&role) {
        return Err(format!(
            "“{role}” is not a three-letter relator code, such as aut."
        ));
    }
    if kind.is_empty() {
        "person".clone_into(&mut kind);
    }
    if !KINDS.contains(&kind.as_str()) {
        return Err(format!("“{kind}” is not person, organization or meeting."));
    }
    if kind != "person" && !dates.is_empty() {
        return Err(format!("“{line}” has dates, which are only for a person."));
    }
    check_uri(&uri)?;
    Ok(Contributor {
        kind,
        name,
        dates,
        role,
        uri,
        display_name: String::new(),
    })
}

fn parse_subject(line: &str) -> Result<Subject, String> {
    let mut parts = line.split('|').map(str::trim);
    let mut next = || parts.next().unwrap_or_default().to_owned();
    let (term, mut scheme, uri) = (next(), next(), next());
    if term.is_empty() {
        return Err(format!("“{line}” has no term."));
    }
    if scheme.is_empty() {
        "local".clone_into(&mut scheme);
    }
    check_uri(&uri)?;
    Ok(Subject { scheme, term, uri })
}

fn parse_identifier(line: &str) -> Result<Identifier, String> {
    let (scheme, value) = line.split_once([' ', ':']).ok_or_else(|| {
        format!("“{line}” needs a scheme and a value, such as isbn 9780141439518.")
    })?;
    let scheme = scheme.to_ascii_lowercase();
    if !IDENTIFIER_SCHEMES.contains(&scheme.as_str()) {
        return Err(format!("“{scheme}” is not a known identifier scheme."));
    }
    let value = value.trim();
    let value = match scheme.as_str() {
        "isbn" => normalize_isbn(value).ok_or_else(|| format!("“{value}” is not a valid ISBN."))?,
        "lccn" => normalize_lccn(value).ok_or_else(|| format!("“{value}” is not a valid LCCN."))?,
        _ if value.is_empty() => return Err(format!("“{line}” has no value.")),
        _ => value.to_owned(),
    };
    Ok(Identifier { scheme, value })
}

/// These become links, so other schemes such as `javascript:` aren't allowed.
fn check_uri(uri: &str) -> Result<(), String> {
    if uri.is_empty() || uri.starts_with("https://") || uri.starts_with("http://") {
        Ok(())
    } else {
        Err(format!("“{uri}” must start with https:// or http://."))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample() -> Record {
        let mut record = Record::default();
        for (field, text) in [
            (Field::Title, "Pride and prejudice"),
            (Field::Subtitle, "a novel"),
            (
                Field::Contributors,
                "Austen, Jane | aut | http://id.loc.gov/authorities/names/n79032879 | | 1775-1817\n\
                 Jones, Vivien | edt\nPenguin Books | pbl |  | organization\nA Meeting | ctb |  | meeting",
            ),
            (Field::Language, "eng"),
            (Field::Summary, "A comedy of manners."),
            (
                Field::Subjects,
                "Courtship--Fiction | lcsh | http://id.loc.gov/authorities/subjects/sh1\n\
                 Love stories | gsafd\nFavourites",
            ),
            (Field::Lcc, "PR4034 .P7 2003b"),
            (Field::Ddc, "823.7"),
            (
                Field::Responsibility,
                "Jane Austen ; edited by Vivien Jones.",
            ),
            (Field::Edition, "New ed."),
            (Field::Publisher, "Penguin Books"),
            (Field::Place, "London"),
            (Field::Published, "2003"),
            (Field::Extent, "xlii, 435 p."),
            (Field::Carrier, "nc"),
            (Field::Series, "Penguin classics"),
            (
                Field::Identifiers,
                "isbn 0-14-143951-3\nlccn 2003265779\noclc 703617314\nissn 0317-8471\ndoi 10.1000/182\nopenlibrary OL37076991M",
            ),
        ] {
            record.set(field, text).unwrap();
        }
        record
    }

    #[test]
    fn every_field_survives_conversion_to_text() {
        let record = sample();
        let mut copy = Record::default();
        let mut parsed = Record::default();
        for field in Field::all() {
            assert_ne!(record.get(field), "", "{field:?}");
            parsed.set(field, &record.get(field)).unwrap();
            copy.copy(field, &record);
        }
        assert_eq!(parsed, record);
        assert_eq!(copy, record);
        assert_eq!(record.cleaned(), record);
    }

    #[test]
    fn isbns_are_checked_and_converted() {
        for (text, isbn) in [
            ("978-0-14-143951-8", Some("9780141439518")),
            ("0141439513", Some("9780141439518")),
            ("0-8044-2957-X", Some("9780804429573")),
            ("0141439514", None),
            ("9780141439519", None),
            ("4006381333931", None),
            ("X141439513", None),
            ("", None),
            ("97801414395é", None),
        ] {
            assert_eq!(normalize_isbn(text).as_deref(), isbn, "{text}");
        }
    }

    #[test]
    fn short_isbns_end_with_a_check_digit() {
        for (body, check) in [("014143951", "3"), ("080442957", "X"), ("000000000", "0")] {
            assert_eq!(isbn10_check(body), check);
        }
    }

    #[test]
    fn lccns_are_normalised() {
        for (text, lccn) in [
            ("  2003265779", Some("2003265779")),
            ("85-2 ", Some("85000002")),
            ("n78-890351", Some("n78890351")),
            ("75-425165//r75", Some("75425165")),
            ("85-1234567", None),
            ("x", None),
            ("2003\"26577", None),
        ] {
            assert_eq!(normalize_lccn(text).as_deref(), lccn, "{text}");
        }
    }

    #[test]
    fn mistakes_are_explained() {
        for (field, text, message) in [
            (Field::Title, " ", "Enter a title."),
            (Field::Language, "English", "three-letter language code"),
            (Field::Carrier, "zz", "not a known carrier type"),
            (Field::Contributors, "| aut", "has no name"),
            (Field::Contributors, "A | author", "relator code"),
            (Field::Contributors, "A | aut |  | robot", "not person"),
            (
                Field::Contributors,
                "A | aut |  | meeting | 1900",
                "only for a person",
            ),
            (
                Field::Contributors,
                "A | aut | javascript:x",
                "must start with",
            ),
            (Field::Subjects, "| lcsh", "has no term"),
            (Field::Subjects, "A | lcsh | data:x", "must start with"),
            (Field::Identifiers, "9780141439518", "needs a scheme"),
            (Field::Identifiers, "isbn 123", "not a valid ISBN"),
            (Field::Identifiers, "lccn 1", "not a valid LCCN"),
            (Field::Identifiers, "ean 123", "not a known identifier"),
            (Field::Identifiers, "doi: ", "has no value"),
        ] {
            let error = Record::default().set(field, text).unwrap_err();
            assert!(error.contains(message), "{error}");
        }
    }

    #[test]
    fn outside_data_is_cleaned_line_by_line() {
        let mut record = sample();
        record.title = "A\0B\n C".to_owned();
        record.carrier = "zz".to_owned();
        record.contributors[0].uri = "javascript:alert(1)".to_owned();
        record.identifiers[0].value = "bad".to_owned();
        let cleaned = record.cleaned();
        assert_eq!(cleaned.title, "A B C");
        assert_eq!(cleaned.carrier, "");
        assert_eq!(cleaned.contributors.len(), record.contributors.len() - 1);
        assert_eq!(cleaned.identifiers.len(), record.identifiers.len() - 1);
        assert_eq!(cleaned.identifier("lccn"), Some("2003265779"));
        assert_eq!(cleaned.identifier("isbn"), None);
    }

    #[test]
    fn dates_lose_the_signs_of_cataloguers() {
        for (text, date) in [
            ("[2018]", "2018"),
            ("[2018?].", "2018?"),
            ("c2003.", "2003"),
            ("© 2003", "2003"),
            ("ca. 1900", "ca. 1900"),
            ("2003, c2002", "2003, c2002"),
            ("circa", "circa"),
            ("", ""),
        ] {
            assert_eq!(tidy_date(text), date, "{text}");
        }
    }

    #[test]
    fn headings_include_the_dates() {
        let contributors = sample().contributors;
        assert_eq!(contributors[0].heading(), "Austen, Jane, 1775-1817");
        assert_eq!(contributors[1].heading(), "Jones, Vivien");
    }

    #[test]
    fn codes_have_labels() {
        assert_eq!(sample().contributors[0].role_label(), "author");
        assert_eq!(label(ROLES, "xyz"), "xyz");
    }
}
