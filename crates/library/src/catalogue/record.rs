//! One publication and the work it contains, in the form shared by the database, web forms, MARC
//! and metadata sources. The fields follow BIBFRAME, see README.md.

use std::{collections::HashSet, hash::Hash};

use serde::{Deserialize, Serialize};

use super::language;

/// Empty text means unknown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Record {
    pub title: String,
    /// The language of the titles, as a BCP 47 tag such as `en` or `zh-Hant`
    pub title_language: String,
    pub subtitle: String,
    pub part_number: String,
    pub part_name: String,
    pub variant_titles: Vec<String>,
    /// The title that a work shares with its translations and other versions
    pub hub: String,
    pub contributors: Vec<Contributor>,
    /// ISO 639-2 codes, the main one first
    pub languages: Vec<String>,
    /// RDA content type codes, see [`CONTENTS`]
    pub contents: Vec<String>,
    pub summary: String,
    pub subjects: Vec<Subject>,
    pub classifications: Vec<Classification>,
    pub relations: Vec<Relation>,

    /// Empty if it is the work's
    pub edition_title: String,
    pub edition_subtitle: String,
    /// Those who only contributed to this edition
    pub edition_contributors: Vec<Contributor>,
    pub responsibility: String,
    pub edition: String,
    /// With `place` and `published`, the first publication
    pub publisher: String,
    pub place: String,
    pub published: String,
    pub copyright: String,
    /// All but the first publication
    pub provisions: Vec<Provision>,
    pub extent: String,
    /// RDA carrier type codes, see [`CARRIERS`]
    pub carriers: Vec<String>,
    pub series: Vec<Series>,
    pub identifiers: Vec<Identifier>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Contributor {
    /// One of [`KINDS`]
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
    /// Whether this is who the work is listed under. At most one is, see [`primary`].
    #[serde(default)]
    pub primary: bool,
    /// The name to show, such as `Jane Austen`. Only known for records from the database, and
    /// ignored when saving them.
    #[serde(skip)]
    pub display_name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Subject {
    /// One of [`SUBJECT_KINDS`]
    #[serde(default = "topic")]
    pub kind: String,
    /// A MARC subject source code
    pub scheme: String,
    pub term: String,
    pub uri: String,
}

fn topic() -> String {
    "topic".to_owned()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Classification {
    /// `lcc`, `ddc`, `nlm`, `udc`, or another MARC classification source code
    pub scheme: String,
    pub class: String,
    /// What is added to the class to identify one book
    pub item: String,
}

/// A link to another work, which the library may not have.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Relation {
    /// One of [`RELATIONSHIPS`]
    pub relationship: String,
    /// Can only be empty if there is a `work`, until it is saved
    pub title: String,
    pub work: Option<String>,
}

/// Who published, distributed or made something, where and when.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Provision {
    /// One of [`PROVISIONS`]
    pub kind: String,
    pub place: String,
    pub agent: String,
    pub date: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Series {
    pub title: String,
    pub number: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Identifier {
    pub scheme: String,
    pub value: String,
    /// Such as `paperback`
    #[serde(default)]
    pub qualifier: String,
    /// Whether it is wrong, or belongs to something else
    #[serde(default)]
    pub invalid: bool,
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
    TitleLanguage,
    Subtitle,
    PartNumber,
    PartName,
    VariantTitles,
    Hub,
    Contributors,
    Languages,
    Contents,
    Summary,
    Subjects,
    Classifications,
    Relations,
    EditionTitle,
    EditionSubtitle,
    EditionContributors,
    Responsibility,
    Edition,
    Publisher,
    Place,
    Published,
    Copyright,
    Provisions,
    Extent,
    Carriers,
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

/// Common RDA content types, from <https://id.loc.gov/vocabulary/contentTypes>.
pub const CONTENTS: &[(&str, &str)] = &[
    ("txt", "text"),
    ("spw", "spoken word"),
    ("sti", "still image"),
    ("cri", "cartographic image"),
    ("ntm", "notated music"),
    ("prm", "performed music"),
    ("snd", "sounds"),
    ("tdi", "two-dimensional moving image"),
    ("tdf", "three-dimensional form"),
    ("tct", "tactile text"),
    ("cop", "computer program"),
    ("cod", "computer dataset"),
];

/// BIBFRAME properties that link works, each with its label on the work that has it, and on the
/// other one.
pub const RELATIONSHIPS: &[(&str, &str, &str)] = &[
    ("translationOf", "Translation of", "Translated as"),
    ("derivativeOf", "Based on", "Basis of"),
    ("partOf", "Part of", "Contains"),
    ("hasPart", "Contains", "Part of"),
    ("precededBy", "Preceded by", "Followed by"),
    ("succeededBy", "Followed by", "Preceded by"),
    ("otherEdition", "Other edition", "Other edition"),
    ("supplementTo", "Supplement to", "Supplemented by"),
    ("accompanies", "Accompanies", "Accompanied by"),
    ("references", "Refers to", "Referred to by"),
    ("relatedTo", "Related to", "Related to"),
];

const KINDS: [&str; 5] = [
    "person",
    "family",
    "organization",
    "jurisdiction",
    "meeting",
];
/// Classes that a BIBFRAME subject can have, with `time` for Temporal and `title` for Hub, and
/// `genre` for a genre or form
const SUBJECT_KINDS: [&str; 10] = [
    "topic",
    "person",
    "family",
    "organization",
    "jurisdiction",
    "meeting",
    "place",
    "time",
    "title",
    "genre",
];
pub const PROVISIONS: &[(&str, &str)] = &[
    ("publication", "Published"),
    ("distribution", "Distributed"),
    ("manufacture", "Manufactured"),
    ("production", "Produced"),
];
const IDENTIFIER_SCHEMES: [&str; 6] = ["isbn", "issn", "lccn", "oclc", "doi", "openlibrary"];

impl Field {
    pub const WORK: [Self; 14] = [
        Self::Title,
        Self::TitleLanguage,
        Self::Subtitle,
        Self::PartNumber,
        Self::PartName,
        Self::VariantTitles,
        Self::Hub,
        Self::Contributors,
        Self::Languages,
        Self::Contents,
        Self::Summary,
        Self::Subjects,
        Self::Classifications,
        Self::Relations,
    ];
    pub const INSTANCE: [Self; 14] = [
        Self::EditionTitle,
        Self::EditionSubtitle,
        Self::EditionContributors,
        Self::Responsibility,
        Self::Edition,
        Self::Publisher,
        Self::Place,
        Self::Published,
        Self::Copyright,
        Self::Provisions,
        Self::Extent,
        Self::Carriers,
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
            Self::TitleLanguage => "title_language",
            Self::Subtitle => "subtitle",
            Self::PartNumber => "part_number",
            Self::PartName => "part_name",
            Self::VariantTitles => "variant_titles",
            Self::Hub => "hub",
            Self::Contributors => "contributors",
            Self::Languages => "languages",
            Self::Contents => "contents",
            Self::Summary => "summary",
            Self::Subjects => "subjects",
            Self::Classifications => "classifications",
            Self::Relations => "relations",
            Self::EditionTitle => "edition_title",
            Self::EditionSubtitle => "edition_subtitle",
            Self::EditionContributors => "edition_contributors",
            Self::Responsibility => "responsibility",
            Self::Edition => "edition",
            Self::Publisher => "publisher",
            Self::Place => "place",
            Self::Published => "published",
            Self::Copyright => "copyright",
            Self::Provisions => "provisions",
            Self::Extent => "extent",
            Self::Carriers => "carriers",
            Self::Series => "series",
            Self::Identifiers => "identifiers",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::TitleLanguage => "Language of the title",
            Self::Subtitle => "Subtitle",
            Self::PartNumber => "Part number",
            Self::PartName => "Part title",
            Self::VariantTitles => "Other titles",
            Self::Hub => "Original title",
            Self::Contributors => "Contributors",
            Self::Languages => "Languages",
            Self::Contents => "Content types",
            Self::Summary => "Summary",
            Self::Subjects => "Subjects and genres",
            Self::Classifications => "Classes",
            Self::Relations => "Related works",
            Self::EditionTitle => "Title of this edition",
            Self::EditionSubtitle => "Subtitle of this edition",
            Self::EditionContributors => "Contributors to this edition",
            Self::Responsibility => "Statement of responsibility",
            Self::Edition => "Edition",
            Self::Publisher => "Publisher",
            Self::Place => "Place of publication",
            Self::Published => "Date of publication",
            Self::Copyright => "Copyright date",
            Self::Provisions => "Other publication, distribution and manufacture",
            Self::Extent => "Extent",
            Self::Carriers => "Carrier types",
            Self::Series => "Series",
            Self::Identifiers => "Identifiers",
        }
    }

    /// Explains the format of fields that need it.
    pub fn hint(self) -> &'static str {
        match self {
            Self::TitleLanguage => {
                "A language tag, such as en, fr or zh-Hant. Screen readers need it to read the title."
            }
            Self::PartNumber => "Such as Volume 2, if this is part of a larger work.",
            Self::VariantTitles => "One per line. Searches find these too.",
            Self::Hub => {
                "Only for translations and other versions. Those with the same original title and \
                 main contributor are listed together."
            }
            Self::Contributors => {
                "One per line: name | role | URI | kind | dates | main. Only the name is required. \
                 The role is a MARC relator code, such as aut, edt, trl or ill. The kind is person, \
                 family, organization, jurisdiction or meeting. The dates are when a person lived, \
                 such as 1775-1817. End a line with main if the work is listed under someone other \
                 than its first author."
            }
            Self::EditionContributors => {
                "Only those who didn’t contribute to other editions, such as who wrote a new \
                 introduction. One per line: name | role | URI | kind | dates."
            }
            Self::Languages => {
                "Three-letter ISO 639-2 codes, such as eng, with spaces between them. The main \
                 one comes first."
            }
            Self::Subjects => {
                "One per line: term | scheme | URI | kind. Only the term is required. The scheme \
                 is a MARC source code, such as lcsh. The kind is topic, person, family, \
                 organization, jurisdiction, meeting, place, time, title or genre."
            }
            Self::Classifications => {
                "One per line: scheme | class | item, such as lcc | PR4034 | .P7 2003. The item \
                 isn’t required. Schemes are lcc, ddc, nlm, udc and other MARC source codes."
            }
            Self::Relations => {
                "One per line: relationship | title | ID. If the library has the other work, its ID \
                 is at the end of its page’s address, and can replace the title. Relationships are \
                 translationOf, derivativeOf, partOf, hasPart, precededBy, succeededBy, \
                 otherEdition, supplementTo, accompanies, references and relatedTo."
            }
            Self::EditionTitle => "Only if it isn’t the work’s title.",
            Self::Provisions => {
                "One per line: kind | place | name | date. The kind is publication, distribution, \
                 manufacture or production."
            }
            Self::Extent => "Such as 435 pages.",
            Self::Series => "One per line: title | number. The number isn’t required.",
            Self::Identifiers => {
                "One per line: scheme value | note | invalid. Only the scheme and value are \
                 required. Schemes are isbn, issn, lccn, oclc, doi and openlibrary. The note can be \
                 paperback, for example. End a line with invalid if the number is wrong, or belongs \
                 to another edition."
            }
            _ => "",
        }
    }

    pub fn multiline(self) -> bool {
        matches!(
            self,
            Self::VariantTitles
                | Self::Contributors
                | Self::Summary
                | Self::Subjects
                | Self::Classifications
                | Self::Relations
                | Self::EditionContributors
                | Self::Provisions
                | Self::Series
                | Self::Identifiers
        )
    }

    /// Whether values are codes with spaces between them.
    pub fn is_codes(self) -> bool {
        matches!(self, Self::Languages | Self::Contents | Self::Carriers)
    }

    /// Whether the value is one of several inside a title or a publication.
    pub fn is_slot(self) -> bool {
        matches!(
            self,
            Self::EditionTitle
                | Self::EditionSubtitle
                | Self::Publisher
                | Self::Place
                | Self::Published
        )
    }

    /// The codes to choose from, if there are only a few.
    pub fn options(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Contents => CONTENTS,
            Self::Carriers => CARRIERS,
            _ => &[],
        }
    }
}

impl Record {
    /// A field as text, in the format that [`Self::set`] reads.
    pub fn get(&self, field: Field) -> String {
        match field {
            Field::VariantTitles => self.variant_titles.join("\n"),
            Field::Contributors => {
                let usual = self.contributors.iter().position(|c| c.role == "aut");
                let main = primary(&self.contributors).filter(|main| Some(*main) != usual);
                let contributors: Vec<_> = self.contributors.iter().enumerate().collect();
                lines(&contributors, |(i, c)| {
                    contributor_line(c, if main == Some(*i) { "main" } else { "" })
                })
            }
            Field::EditionContributors => {
                lines(&self.edition_contributors, |c| contributor_line(c, ""))
            }
            Field::Languages => self.languages.join(" "),
            Field::Contents => self.contents.join(" "),
            Field::Carriers => self.carriers.join(" "),
            Field::Subjects => lines(&self.subjects, |s| {
                let kind = if s.kind == "topic" { "" } else { &s.kind };
                join(&[&s.term, &s.scheme, &s.uri, kind])
            }),
            Field::Classifications => lines(&self.classifications, |c| {
                join(&[&c.scheme, &c.class, &c.item])
            }),
            Field::Relations => lines(&self.relations, |r| {
                join(&[
                    &r.relationship,
                    &r.title,
                    r.work.as_deref().unwrap_or_default(),
                ])
            }),
            Field::Provisions => lines(&self.provisions, |p| {
                join(&[&p.kind, &p.place, &p.agent, &p.date])
            }),
            Field::Series => lines(&self.series, |s| join(&[&s.title, &s.number])),
            Field::Identifiers => lines(&self.identifiers, |i| {
                let number = format!("{} {}", i.scheme, i.value);
                let status = if i.invalid { "invalid" } else { "" };
                join(&[&number, &i.qualifier, status])
            }),
            _ => self.text(field).cloned().unwrap_or_default(),
        }
    }

    /// Reads a field from text. The error is written for whoever typed it.
    pub fn set(&mut self, field: Field, text: &str) -> Result<(), String> {
        let text = clean(text, field.multiline());
        match field {
            Field::VariantTitles => {
                self.variant_titles = parse_lines(&text, |line| Ok(line.to_owned()))?;
            }
            Field::Contributors => {
                let mut contributors = parse_lines(&text, parse_contributor)?;
                if contributors.iter().filter(|c| c.primary).count() > 1 {
                    return Err("Only one contributor can be the main one.".to_owned());
                }
                if let Some(main) = primary(&contributors)
                    && let Some(main) = contributors.get_mut(main)
                {
                    main.primary = true;
                }
                self.contributors = contributors;
            }
            Field::EditionContributors => {
                let contributors = parse_lines(&text, parse_contributor)?;
                if contributors.iter().any(|c| c.primary) {
                    return Err("The main contributor belongs to the whole work.".to_owned());
                }
                self.edition_contributors = contributors;
            }
            Field::Languages => {
                self.languages = parse_codes(&text, |code| {
                    language::is_code(code).then_some(()).ok_or_else(|| {
                        format!("“{code}” is not a three-letter language code, such as eng.")
                    })
                })?;
            }
            Field::Contents => {
                self.contents = parse_codes(&text, |code| known(CONTENTS, code, "content type"))?;
            }
            Field::Carriers => {
                self.carriers = parse_codes(&text, |code| known(CARRIERS, code, "carrier type"))?;
            }
            Field::Subjects => self.subjects = parse_lines(&text, parse_subject)?,
            Field::Classifications => {
                self.classifications = parse_lines(&text, parse_classification)?;
            }
            Field::Relations => self.relations = parse_lines(&text, parse_relation)?,
            Field::Provisions => self.provisions = parse_lines(&text, parse_provision)?,
            Field::Series => self.series = parse_lines(&text, parse_series)?,
            Field::Identifiers => {
                let mut seen = HashSet::new();
                self.identifiers = parse_lines(&text, parse_identifier)?;
                // The short and the long form of an ISBN are the same.
                self.identifiers
                    .retain(|i| seen.insert((i.scheme.clone(), i.value.clone())));
            }
            Field::TitleLanguage if !text.is_empty() && !language::is_tag(&text) => {
                return Err(format!(
                    "“{text}” is not a language tag, such as en or zh-Hant."
                ));
            }
            Field::Title if text.is_empty() => return Err("Enter a title.".to_owned()),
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
            Field::VariantTitles => self.variant_titles.clone_from(&from.variant_titles),
            Field::Contributors => self.contributors.clone_from(&from.contributors),
            Field::EditionContributors => {
                self.edition_contributors
                    .clone_from(&from.edition_contributors);
            }
            Field::Languages => self.languages.clone_from(&from.languages),
            Field::Contents => self.contents.clone_from(&from.contents),
            Field::Carriers => self.carriers.clone_from(&from.carriers),
            Field::Subjects => self.subjects.clone_from(&from.subjects),
            Field::Classifications => self.classifications.clone_from(&from.classifications),
            Field::Relations => self.relations.clone_from(&from.relations),
            Field::Provisions => self.provisions.clone_from(&from.provisions),
            Field::Series => self.series.clone_from(&from.series),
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
            let text = self.get(field);
            // Each value separately, so that one bad identifier doesn't lose the others.
            let separator = match field {
                Field::Languages | Field::Contents | Field::Carriers => " ",
                Field::Summary => "",
                _ if field.multiline() => "\n",
                _ => "",
            };
            if separator.is_empty() {
                let _ = cleaned.set(field, &text);
            } else {
                let good: Vec<_> = text
                    .split(separator)
                    .filter(|value| Self::default().set(field, value).is_ok())
                    .collect();
                let _ = cleaned.set(field, &good.join(separator));
            }
        }
        cleaned
    }

    /// The title with the part of the work that this is. The database has the same, as
    /// `works.full_title`.
    pub fn full_title(&self) -> String {
        let part = match (self.part_number.as_str(), self.part_name.as_str()) {
            ("", "") => return self.title.clone(),
            ("", part) | (part, "") => part.to_owned(),
            (number, name) => format!("{number}, {name}"),
        };
        format!("{}. {part}", self.title)
    }

    /// The same record for adding an edition to a work that the library has. Another title is then
    /// only that edition's.
    #[must_use]
    pub fn as_edition_of(&self, work: &Self) -> Self {
        let mut record = self.clone();
        if record.edition_title.is_empty()
            && self.full_title().to_lowercase() != work.full_title().to_lowercase()
        {
            record.edition_title = self.full_title();
            record.edition_subtitle.clone_from(&self.subtitle);
        }
        record
    }

    /// Where to shelve a copy, until someone says otherwise.
    pub fn call_number(&self) -> String {
        let of = |scheme: &str| self.classifications.iter().find(|c| c.scheme == scheme);
        of("lcc")
            .or_else(|| of("ddc"))
            .map_or_default(Classification::number)
    }

    /// The first valid identifier of this kind.
    pub fn identifier(&self, scheme: &str) -> Option<&str> {
        self.identifiers
            .iter()
            .find(|identifier| identifier.scheme == scheme && !identifier.invalid)
            .map(|identifier| identifier.value.as_str())
    }

    fn text(&self, field: Field) -> Option<&String> {
        Some(match field {
            Field::Title => &self.title,
            Field::TitleLanguage => &self.title_language,
            Field::Subtitle => &self.subtitle,
            Field::PartNumber => &self.part_number,
            Field::PartName => &self.part_name,
            Field::Hub => &self.hub,
            Field::Summary => &self.summary,
            Field::EditionTitle => &self.edition_title,
            Field::EditionSubtitle => &self.edition_subtitle,
            Field::Responsibility => &self.responsibility,
            Field::Edition => &self.edition,
            Field::Publisher => &self.publisher,
            Field::Place => &self.place,
            Field::Published => &self.published,
            Field::Copyright => &self.copyright,
            Field::Extent => &self.extent,
            _ => return None,
        })
    }

    fn text_mut(&mut self, field: Field) -> Option<&mut String> {
        Some(match field {
            Field::Title => &mut self.title,
            Field::TitleLanguage => &mut self.title_language,
            Field::Subtitle => &mut self.subtitle,
            Field::PartNumber => &mut self.part_number,
            Field::PartName => &mut self.part_name,
            Field::Hub => &mut self.hub,
            Field::Summary => &mut self.summary,
            Field::EditionTitle => &mut self.edition_title,
            Field::EditionSubtitle => &mut self.edition_subtitle,
            Field::Responsibility => &mut self.responsibility,
            Field::Edition => &mut self.edition,
            Field::Publisher => &mut self.publisher,
            Field::Place => &mut self.place,
            Field::Published => &mut self.published,
            Field::Copyright => &mut self.copyright,
            Field::Extent => &mut self.extent,
            _ => return None,
        })
    }
}

impl Classification {
    pub fn number(&self) -> String {
        if self.item.is_empty() {
            self.class.clone()
        } else {
            format!("{} {}", self.class, self.item)
        }
    }
}

/// Finds who a work is listed under: who was marked, or else its first author.
pub fn primary(contributors: &[Contributor]) -> Option<usize> {
    contributors
        .iter()
        .position(|c| c.primary)
        .or_else(|| contributors.iter().position(|c| c.role == "aut"))
}

/// The RDA media type of a carrier, as a code and a label. It is the first letter of the code.
pub fn media(carrier: &str) -> Option<(&'static str, &'static str)> {
    Some(match carrier.chars().next()? {
        'n' => ("n", "unmediated"),
        'c' => ("c", "computer"),
        's' => ("s", "audio"),
        'v' => ("v", "video"),
        'h' => ("h", "microform"),
        _ => return None,
    })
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
        if self.dates.is_empty() {
            self.name.clone()
        } else {
            format!("{}, {}", self.name, self.dates)
        }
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

fn contributor_line(c: &Contributor, main: &str) -> String {
    let kind = if c.kind == "person" { "" } else { &c.kind };
    join(&[&c.name, &c.role, &c.uri, kind, &c.dates, main])
}

/// Reads codes with spaces between them.
fn parse_codes(
    text: &str,
    check: impl Fn(&str) -> Result<(), String>,
) -> Result<Vec<String>, String> {
    let mut codes: Vec<String> = Vec::new();
    for code in text.split_whitespace() {
        check(code)?;
        if !codes.iter().any(|known| known == code) {
            codes.push(code.to_owned());
        }
    }
    Ok(codes)
}

fn known(list: &[(&str, &str)], code: &str, what: &str) -> Result<(), String> {
    if list.iter().any(|(known, _)| *known == code) {
        Ok(())
    } else {
        Err(format!("“{code}” is not a known {what}."))
    }
}

fn parse_lines<T: Clone + Eq + Hash>(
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
    let primary = match next().as_str() {
        "" => false,
        "main" => true,
        other => return Err(format!("“{other}” is not main, which can only end a line.")),
    };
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
        return Err(format!(
            "“{kind}” is not person, family, organization, jurisdiction or meeting."
        ));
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
        primary,
        display_name: String::new(),
    })
}

fn parse_subject(line: &str) -> Result<Subject, String> {
    let mut parts = line.split('|').map(str::trim);
    let mut next = || parts.next().unwrap_or_default().to_owned();
    let (term, mut scheme, uri, mut kind) = (next(), next(), next(), next());
    if term.is_empty() {
        return Err(format!("“{line}” has no term."));
    }
    if scheme.is_empty() {
        "local".clone_into(&mut scheme);
    }
    if kind.is_empty() {
        "topic".clone_into(&mut kind);
    }
    if !SUBJECT_KINDS.contains(&kind.as_str()) {
        return Err(format!("“{kind}” is not a known kind of subject."));
    }
    check_uri(&uri)?;
    Ok(Subject {
        kind,
        scheme,
        term,
        uri,
    })
}

fn parse_classification(line: &str) -> Result<Classification, String> {
    let mut parts = line.split('|').map(str::trim);
    let mut next = || parts.next().unwrap_or_default().to_owned();
    let (scheme, class, item) = (next().to_lowercase(), next(), next());
    if scheme.is_empty() || class.is_empty() {
        return Err(format!(
            "“{line}” needs a scheme and a class, such as ddc | 823.7."
        ));
    }
    Ok(Classification {
        scheme,
        class,
        item,
    })
}

fn parse_relation(line: &str) -> Result<Relation, String> {
    let mut parts = line.split('|').map(str::trim);
    let mut next = || parts.next().unwrap_or_default().to_owned();
    let (relationship, title, work) = (next(), next(), next());
    if !RELATIONSHIPS
        .iter()
        .any(|(known, ..)| *known == relationship)
    {
        return Err(format!("“{relationship}” is not a known relationship."));
    }
    let work = if work.is_empty() {
        None
    } else {
        let valid = work.len() == 12 && work.bytes().all(|b| b.is_ascii_alphanumeric());
        if !valid || !work.starts_with('w') {
            return Err(format!("“{work}” is not the ID of a work."));
        }
        Some(work)
    };
    if title.is_empty() && work.is_none() {
        return Err(format!("“{line}” needs the other work’s title or ID."));
    }
    Ok(Relation {
        relationship,
        title,
        work,
    })
}

fn parse_provision(line: &str) -> Result<Provision, String> {
    let mut parts = line.split('|').map(str::trim);
    let mut next = || parts.next().unwrap_or_default().to_owned();
    let (kind, place, agent, date) = (next(), next(), next(), next());
    if !PROVISIONS.iter().any(|(known, _)| *known == kind) {
        return Err(format!(
            "“{kind}” is not publication, distribution, manufacture or production."
        ));
    }
    if place.is_empty() && agent.is_empty() && date.is_empty() {
        return Err(format!("“{line}” needs a place, a name or a date."));
    }
    Ok(Provision {
        kind,
        place,
        agent,
        date,
    })
}

fn parse_series(line: &str) -> Result<Series, String> {
    let mut parts = line.split('|').map(str::trim);
    let mut next = || parts.next().unwrap_or_default().to_owned();
    let (title, number) = (next(), next());
    if title.is_empty() {
        return Err(format!("“{line}” has no title."));
    }
    Ok(Series { title, number })
}

fn parse_identifier(line: &str) -> Result<Identifier, String> {
    let mut parts = line.split('|').map(str::trim);
    let number = parts.next().unwrap_or_default();
    let qualifier = parts.next().unwrap_or_default().to_owned();
    let invalid = match parts.next().unwrap_or_default() {
        "" => false,
        "invalid" => true,
        other => {
            return Err(format!(
                "“{other}” is not invalid, which can only end a line."
            ));
        }
    };
    let (scheme, value) = number.split_once([' ', ':']).ok_or_else(|| {
        format!("“{line}” needs a scheme and a value, such as isbn 9780141439518.")
    })?;
    let scheme = scheme.to_ascii_lowercase();
    if !IDENTIFIER_SCHEMES.contains(&scheme.as_str()) {
        return Err(format!("“{scheme}” is not a known identifier scheme."));
    }
    let value = value.trim();
    let normalized = match scheme.as_str() {
        "isbn" => normalize_isbn(value),
        "lccn" => normalize_lccn(value),
        _ => Some(value.to_owned()),
    };
    let value = match normalized {
        _ if value.is_empty() => return Err(format!("“{line}” has no value.")),
        Some(value) => value,
        None if invalid => value.to_owned(),
        None => {
            let name = scheme.to_uppercase();
            return Err(format!("“{value}” is not a valid {name}."));
        }
    };
    Ok(Identifier {
        scheme,
        value,
        qualifier,
        invalid,
    })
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
            (Field::TitleLanguage, "en"),
            (Field::Subtitle, "a novel"),
            (
                Field::Contributors,
                "Austen, Jane | aut | http://id.loc.gov/authorities/names/n79032879 | | 1775-1817\n\
                 Jones, Vivien | edt\nA Meeting | ctb |  | meeting\nA Family | ctb |  | family\n\
                 France | ctb |  | jurisdiction",
            ),
            (Field::PartNumber, "Volume 1"),
            (Field::PartName, "Meryton"),
            (Field::VariantTitles, "First impressions\nP & P"),
            (Field::Hub, "Pride and prejudice (1813)"),
            (Field::Languages, "eng fre"),
            (Field::Contents, "txt sti"),
            (Field::Summary, "A comedy of manners."),
            (
                Field::Subjects,
                "Courtship--Fiction | lcsh | http://id.loc.gov/authorities/subjects/sh1\n\
                 Love stories | gsafd |  | genre\nFavourites\n\
                 Austen, Jane, 1775-1817--Influence | lcsh |  | person\nA Family | lcsh |  | family\n\
                 Penguin | lcsh |  | organization\nFrance | lcsh |  | jurisdiction\n\
                 A Meeting | lcsh |  | meeting\nEngland | lcsh |  | place\n\
                 1800-1899 | fast |  | time\nEmma | lcsh |  | title",
            ),
            (
                Field::Classifications,
                "lcc | PR4034 | .P7 2003b\nddc | 823.7\nnlm | W1\nudc | 821\nbisacsh | FIC",
            ),
            (
                Field::Relations,
                "translationOf | A\nderivativeOf | B\npartOf | C\nhasPart | D\nprecededBy | E\n\
                 succeededBy | F\notherEdition | G\nsupplementTo | H\naccompanies | I\n\
                 references | J\nrelatedTo | K",
            ),
            (Field::EditionTitle, "Pride & prejudice"),
            (Field::EditionSubtitle, "the novel"),
            (
                Field::EditionContributors,
                "Penguin Books | pbl |  | organization",
            ),
            (
                Field::Responsibility,
                "Jane Austen ; edited by Vivien Jones.",
            ),
            (Field::Edition, "New ed."),
            (Field::Publisher, "Penguin Books"),
            (Field::Place, "London"),
            (Field::Published, "2003"),
            (Field::Copyright, "2002"),
            (
                Field::Provisions,
                "publication | New York | Penguin\ndistribution |  | A Distributor | 2004\n\
                 manufacture | Leipzig\nproduction |  |  | 2001",
            ),
            (Field::Extent, "xlii, 435 p."),
            (Field::Carriers, "nc cd"),
            (Field::Series, "Penguin classics | 12\nAusten"),
            (
                Field::Identifiers,
                "isbn 0-14-143951-3 | paperback\nisbn 0-00 | e-book | invalid\nlccn 2003265779\noclc 703617314\nissn 0317-8471\ndoi 10.1000/182\nopenlibrary OL37076991M",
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
            (
                Field::Languages,
                "eng English",
                "three-letter language code",
            ),
            (Field::Carriers, "nc zz", "not a known carrier type"),
            (Field::Contents, "nc", "not a known content type"),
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
            (Field::Contributors, "A | aut |  |  |  | x", "is not main"),
            (
                Field::Contributors,
                "A | aut |  |  |  | main\nB | aut |  |  |  | main",
                "Only one",
            ),
            (
                Field::EditionContributors,
                "A | aut |  |  |  | main",
                "the whole work",
            ),
            (Field::Subjects, "A | lcsh |  | thing", "not a known kind"),
            (Field::Classifications, "ddc", "needs a scheme and a class"),
            (
                Field::Classifications,
                "| 823.7",
                "needs a scheme and a class",
            ),
            (Field::Relations, "like | A", "not a known relationship"),
            (Field::Relations, "partOf", "title or ID"),
            (Field::Relations, "partOf | A | 1", "not the ID of a work"),
            (Field::Provisions, "sale | London", "is not publication"),
            (Field::Provisions, "publication", "needs a place"),
            (Field::Series, "| 1", "has no title"),
            (
                Field::Identifiers,
                "isbn 9780141439518 |  | x",
                "is not invalid",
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
        record.carriers.insert(0, "zz".to_owned());
        record.contributors[0].uri = "javascript:alert(1)".to_owned();
        record.identifiers[0].value = "bad".to_owned();
        let cleaned = record.cleaned();
        assert_eq!(cleaned.title, "A B C");
        assert_eq!(cleaned.carriers, ["nc", "cd"]);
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
    fn a_work_has_one_main_contributor() {
        let mut record = Record::default();
        let main = |record: &Record| primary(&record.contributors);
        for (text, expected) in [
            ("A | edt\nB | aut\nC | aut", Some(1)),
            ("A | aut\nB | cmp |  |  |  | main", Some(1)),
            ("A | edt", None),
            ("", None),
        ] {
            record.set(Field::Contributors, text).unwrap();
            assert_eq!(main(&record), expected, "{text}");
            let marked = record.contributors.iter().filter(|c| c.primary).count();
            assert_eq!(marked, usize::from(expected.is_some()));
            // Only written if it isn't the first author.
            assert_eq!(record.get(Field::Contributors), text);
        }
    }

    #[test]
    fn parts_follow_the_title() {
        for (number, name, full) in [
            ("", "", "Faust"),
            ("Part 1", "", "Faust. Part 1"),
            ("", "Urfaust", "Faust. Urfaust"),
            ("Part 1", "Urfaust", "Faust. Part 1, Urfaust"),
        ] {
            let record = Record {
                title: "Faust".to_owned(),
                part_number: number.to_owned(),
                part_name: name.to_owned(),
                ..Record::default()
            };
            assert_eq!(record.full_title(), full);
        }
    }

    #[test]
    fn editions_keep_a_title_of_their_own() {
        let titled = |title: &str| Record {
            title: title.to_owned(),
            subtitle: "a novel".to_owned(),
            ..Record::default()
        };
        let work = titled("Northern Lights");
        let same = titled("Northern lights").as_edition_of(&work);
        assert_eq!(same.edition_title, "");
        assert_eq!(same.edition_subtitle, "");
        let other = titled("The Golden Compass").as_edition_of(&work);
        assert_eq!(other.edition_title, "The Golden Compass");
        assert_eq!(other.edition_subtitle, "a novel");
        let mut kept = titled("The Golden Compass");
        kept.edition_title = "Compass".to_owned();
        assert_eq!(kept.as_edition_of(&work).edition_title, "Compass");
    }

    #[test]
    fn call_numbers_prefer_the_library_of_congress() {
        let mut record = sample();
        assert_eq!(record.call_number(), "PR4034 .P7 2003b");
        record.classifications.remove(0);
        assert_eq!(record.call_number(), "823.7");
        record.classifications.remove(0);
        assert_eq!(record.call_number(), "");
    }

    #[test]
    fn invalid_identifiers_are_kept_but_not_used() {
        let mut record = Record::default();
        let text = "isbn 123 |  | invalid\nisbn 0141439513\nisbn 9780141439518 | paperback";
        record.set(Field::Identifiers, text).unwrap();
        assert_eq!(
            record.get(Field::Identifiers),
            "isbn 123 |  | invalid\nisbn 9780141439518"
        );
        assert_eq!(record.identifier("isbn"), Some("9780141439518"));
    }

    #[test]
    fn codes_have_labels() {
        for (code, media_type) in CARRIERS.iter().map(|(code, _)| (code, media(code))) {
            assert!(media_type.is_some_and(|(media, _)| code.starts_with(media)));
        }
        assert_eq!(media("xx"), None);
        assert_eq!(sample().contributors[0].role_label(), "author");
        assert_eq!(label(ROLES, "xyz"), "xyz");
    }
}
