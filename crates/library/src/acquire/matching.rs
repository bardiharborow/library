//! Decides whether a file from a source is an edition of a work. The same facts always lead to the same
//! decision, and what isn't known never counts as a match.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    catalogue::{Record, record::primary},
    sources::enrich::fold,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    /// Such as `1775-1817`
    pub dates: String,
    /// A MARC relator code
    pub role: String,
}

/// A file that a source offers
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub media_type: String,
    pub address: String,
    pub size: Option<u64>,
    /// Changes when the source makes the file again
    pub revision: String,
}

/// What a source says about an edition.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    pub provider: String,
    pub edition: String,
    pub title: String,
    pub creators: Vec<Person>,
    /// ISO 639-2 codes
    pub languages: Vec<String>,
    pub issued: String,
    pub files: Vec<Offer>,
}

impl Facts {
    /// The parts that a decision depends on. New files don't change which book it is.
    pub fn digest(&self, ours: &Ours) -> Vec<u8> {
        let theirs = (
            &self.provider,
            &self.edition,
            &self.title,
            &self.creators,
            &self.languages,
        );
        // Serializing plain text can't fail.
        Sha256::digest(serde_json::to_vec(&(ours, theirs)).unwrap_or_default()).to_vec()
    }

    pub fn creator_names(&self) -> String {
        self.creators
            .iter()
            .map(|person| person.name.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// What the library says about a work.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ours {
    pub titles: Vec<String>,
    pub part: String,
    pub creator: Option<Person>,
    pub translators: Vec<Person>,
    /// Whether this is a translation, as far as anyone has said
    pub translated: bool,
    pub language: String,
}

impl Ours {
    pub fn new(record: &Record, language: &str) -> Self {
        let mut titles = vec![record.title.clone()];
        if !record.subtitle.is_empty() {
            titles.push(format!("{}: {}", record.title, record.subtitle));
        }
        titles.extend(record.variant_titles.iter().cloned());
        let person = |person: &crate::catalogue::Contributor| Person {
            name: person.name.clone(),
            dates: person.dates.clone(),
            role: person.role.clone(),
        };
        let translators: Vec<Person> = record
            .contributors
            .iter()
            .chain(&record.edition_contributors)
            .filter(|contributor| contributor.role == "trl")
            .map(person)
            .collect();
        Self {
            titles,
            part: [record.part_number.as_str(), record.part_name.as_str()]
                .join(" ")
                .trim()
                .to_owned(),
            creator: primary(&record.contributors)
                .and_then(|index| record.contributors.get(index))
                .map(person),
            translated: !translators.is_empty()
                || (!record.hub.is_empty() && fold(&record.hub) != fold(&record.title)),
            translators,
            language: language.to_owned(),
        }
    }

    /// The titles to look for in an index
    pub fn keys(&self) -> Vec<String> {
        let keys: BTreeSet<String> = self
            .titles
            .iter()
            .flat_map(|title| [fold(title), title_key(title)])
            .filter(|key| !key.is_empty())
            .collect();
        keys.into_iter().collect()
    }
}

/// The title without what comes after it, in the form that is compared.
pub fn title_key(title: &str) -> String {
    let main = title.lines().next().unwrap_or("");
    let main = main.split([':', ';']).next().unwrap_or(main);
    fold(main)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agreement {
    Same,
    Unknown,
    Conflict,
}

/// One thing that was compared, for people to follow the decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub what: String,
    pub result: Agreement,
    pub note: String,
}

impl Check {
    pub fn result_label(&self) -> &'static str {
        match self.result {
            Agreement::Same => "Agrees",
            Agreement::Unknown => "Unclear",
            Agreement::Conflict => "Differs",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Match,
    Review,
    No,
}

/// Titles that many books share, so that they say little by themselves.
const COMMON: [&str; 24] = [
    "poems",
    "works",
    "letters",
    "plays",
    "essays",
    "stories",
    "short stories",
    "collected poems",
    "collected works",
    "complete works",
    "selected poems",
    "selected works",
    "selections",
    "poetry",
    "novels",
    "tales",
    "autobiography",
    "memoirs",
    "history",
    "speeches",
    "sermons",
    "sonnets",
    "fables",
    "fairy tales",
];

/// Words for parts and shortened versions, whose numbers have to be the same.
fn scope(title: &str) -> BTreeSet<String> {
    let folded = fold(title);
    let words: Vec<&str> = folded.split(' ').collect();
    let mut scope = BTreeSet::new();
    for (index, word) in words.iter().enumerate() {
        let next = words.get(index + 1).copied().unwrap_or("");
        match *word {
            "vol" | "volume" | "part" | "book" | "tome" | "band" | "teil" | "number" | "no"
                if number(next).is_some() =>
            {
                scope.insert(format!("part {}", number(next).unwrap_or_default()));
            }
            "abridged" | "condensed" | "simplified" | "retold" | "adapted" => {
                scope.insert("abridged".to_owned());
            }
            "index" | "extracts" | "selections" | "excerpts" | "selected" => {
                scope.insert("selection".to_owned());
            }
            _ => {}
        }
    }
    scope
}

/// Numbers up to 39 in Roman form are enough for volumes.
fn number(word: &str) -> Option<u32> {
    if let Ok(number) = word.parse() {
        return Some(number);
    }
    let words = [
        "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    if let Some(index) = words.iter().position(|known| *known == word) {
        return u32::try_from(index + 1).ok();
    }
    (1..40).find(|number| roman(*number) == word)
}

fn roman(mut number: u32) -> String {
    let mut text = String::new();
    for (value, letters) in [(10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while number >= value {
            text.push_str(letters);
            number -= value;
        }
    }
    text
}

fn name_key(name: &str) -> Vec<String> {
    // Some catalogues explain initials in parentheses.
    let plain = name.split('(').next().unwrap_or(name);
    let mut words: Vec<String> = fold(plain)
        .split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    words.sort();
    words
}

/// The years of birth and death
fn years(dates: &str) -> (Option<&str>, Option<&str>) {
    let (born, died) = dates.split_once(['-', '–']).unwrap_or((dates, ""));
    let year = |text: &'_ str| -> bool {
        text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_digit())
    };
    (
        Some(born.trim()).filter(|text| year(text)),
        Some(died.trim()).filter(|text| year(text)),
    )
}

/// Whether two names stand for the same person. A name alone isn't enough, because people share them.
pub fn same_person(one: &Person, other: &Person) -> Agreement {
    let ((born, died), (other_born, other_died)) = (years(&one.dates), years(&other.dates));
    let differs = |a: Option<&str>, b: Option<&str>| matches!((a, b), (Some(a), Some(b)) if a != b);
    let (name, other_name) = (name_key(&one.name), name_key(&other.name));
    let shared = name
        .iter()
        .filter(|word| word.len() > 1 && other_name.contains(word))
        .count();
    if shared == 0 || differs(born, other_born) || differs(died, other_died) {
        return Agreement::Conflict;
    }
    let dated = (born.is_some() && born == other_born) || (died.is_some() && died == other_died);
    if name == other_name && dated {
        Agreement::Same
    } else {
        Agreement::Unknown
    }
}

/// Compares a work with what a source has. `hint` is set if another catalogue says that they belong
/// together.
#[expect(
    clippy::too_many_lines,
    reason = "the rules read best in the order in which they apply"
)]
pub fn compare(ours: &Ours, theirs: &Facts, hint: bool) -> (Verdict, Vec<Check>) {
    let mut checks = Vec::new();
    let mut check = |what: &str, result: Agreement, note: String| {
        checks.push(Check {
            what: what.to_owned(),
            result,
            note,
        });
    };

    let keys: BTreeSet<String> = ours.titles.iter().map(|title| fold(title)).collect();
    let mains: BTreeSet<String> = ours.titles.iter().map(|title| title_key(title)).collect();
    let (full, main) = (fold(&theirs.title), title_key(&theirs.title));
    let title = if full.is_empty() {
        Agreement::Unknown
    } else if keys.contains(&full) || keys.contains(&main) || mains.contains(&full) {
        Agreement::Same
    } else if hint || mains.contains(&main) {
        // The same main title with different subtitles can be another book.
        Agreement::Unknown
    } else {
        Agreement::Conflict
    };
    check(
        "Title",
        title,
        format!("The source has “{}”.", theirs.title.replace('\n', ": ")),
    );
    if COMMON.contains(&main.as_str()) {
        check(
            "Title",
            Agreement::Unknown,
            "Many books have this title.".to_owned(),
        );
    }

    let creators: Vec<&Person> = theirs
        .creators
        .iter()
        .filter(|person| matches!(person.role.as_str(), "aut" | "cre"))
        .collect();
    let (creator, note) = match &ours.creator {
        None => (
            Agreement::Unknown,
            "The library names no author.".to_owned(),
        ),
        Some(_) if creators.is_empty() => {
            (Agreement::Unknown, "The source names no author.".to_owned())
        }
        Some(creator) => {
            let results: Vec<Agreement> = creators
                .iter()
                .map(|person| same_person(creator, person))
                .collect();
            let result = if results.contains(&Agreement::Same) {
                Agreement::Same
            } else if results.contains(&Agreement::Unknown) {
                Agreement::Unknown
            } else {
                Agreement::Conflict
            };
            let names: Vec<String> = creators.iter().map(|person| heading(person)).collect();
            (
                result,
                format!(
                    "The library has {}, and the source {}.",
                    heading(creator),
                    names.join("; ")
                ),
            )
        }
    };
    check("Author", creator, note);

    let language = match theirs.languages.as_slice() {
        _ if ours.language.is_empty() => Agreement::Unknown,
        [] => Agreement::Unknown,
        [language] if *language == ours.language => Agreement::Same,
        languages if languages.contains(&ours.language) => Agreement::Unknown,
        _ => Agreement::Conflict,
    };
    check(
        "Language",
        language,
        format!(
            "The library has “{}”, and the source “{}”.",
            ours.language,
            theirs.languages.join(" ")
        ),
    );

    let mut ours_scope = ours.titles.first().map_or_default(|title| scope(title));
    ours_scope.extend(scope(&ours.part));
    if ours_scope.is_empty() && !ours.part.is_empty() {
        ours_scope.extend(number(&fold(&ours.part)).map(|number| format!("part {number}")));
    }
    let theirs_scope = scope(&theirs.title);
    let parts = |scope: &BTreeSet<String>| {
        scope
            .iter()
            .filter(|word| word.starts_with("part "))
            .cloned()
            .collect::<Vec<_>>()
    };
    let scope = if ours_scope == theirs_scope && (ours.part.is_empty() || !ours_scope.is_empty()) {
        Agreement::Same
    } else if !parts(&ours_scope).is_empty()
        && !parts(&theirs_scope).is_empty()
        && parts(&ours_scope) != parts(&theirs_scope)
    {
        Agreement::Conflict
    } else {
        Agreement::Unknown
    };
    let words = |scope: &BTreeSet<String>| {
        if scope.is_empty() {
            "nothing".to_owned()
        } else {
            scope.iter().cloned().collect::<Vec<_>>().join(", ")
        }
    };
    check(
        "Part or version",
        scope,
        format!(
            "The library says {}, and the source {}.",
            words(&ours_scope),
            words(&theirs_scope)
        ),
    );

    let translators: Vec<&Person> = theirs
        .creators
        .iter()
        .filter(|person| person.role == "trl")
        .collect();
    let translation = match (ours.translators.as_slice(), translators.as_slice()) {
        ([], []) if ours.translated => Agreement::Unknown,
        ([], []) => Agreement::Same,
        ([], _) | (_, []) => Agreement::Unknown,
        (ours, theirs) => {
            let same = |person: &Person| {
                theirs
                    .iter()
                    .any(|other| name_key(&other.name) == name_key(&person.name))
            };
            if ours.iter().all(same) {
                Agreement::Same
            } else {
                Agreement::Conflict
            }
        }
    };
    let names = |people: &mut dyn Iterator<Item = &Person>| {
        let names: Vec<&str> = people.map(|person| person.name.as_str()).collect();
        if names.is_empty() {
            "nobody".to_owned()
        } else {
            names.join("; ")
        }
    };
    check(
        "Translator",
        translation,
        format!(
            "The library names {}, and the source {}.",
            names(&mut ours.translators.iter()),
            names(&mut translators.iter().copied())
        ),
    );

    let verdict = if checks
        .iter()
        .any(|check| check.result == Agreement::Conflict)
    {
        Verdict::No
    } else if checks.iter().all(|check| check.result == Agreement::Same) {
        Verdict::Match
    } else {
        Verdict::Review
    };
    (verdict, checks)
}

fn heading(person: &Person) -> String {
    if person.dates.is_empty() {
        person.name.clone()
    } else {
        format!("{}, {}", person.name, person.dates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, dates: &str, role: &str) -> Person {
        Person {
            name: name.to_owned(),
            dates: dates.to_owned(),
            role: role.to_owned(),
        }
    }

    fn ours() -> Ours {
        Ours {
            titles: vec!["Emma".to_owned()],
            creator: Some(person("Austen, Jane", "1775-1817", "aut")),
            language: "eng".to_owned(),
            ..Ours::default()
        }
    }

    fn theirs() -> Facts {
        Facts {
            provider: "gutenberg".to_owned(),
            edition: "158".to_owned(),
            title: "Emma".to_owned(),
            creators: vec![person("Austen, Jane", "1775-1817", "aut")],
            languages: vec!["eng".to_owned()],
            ..Facts::default()
        }
    }

    type Change = fn(&mut Ours, &mut Facts);

    #[test]
    #[expect(clippy::too_many_lines, reason = "one list of cases")]
    fn only_complete_evidence_is_a_match() {
        assert_eq!(compare(&ours(), &theirs(), false).0, Verdict::Match);
        let cases: [(&str, Change, Verdict); 19] = [
            (
                "another title",
                |_, theirs| theirs.title = "Emma's War".to_owned(),
                Verdict::No,
            ),
            (
                "another subtitle",
                |ours, theirs| {
                    ours.titles = vec!["Emma: A Novel".to_owned()];
                    theirs.title = "Emma: A Life".to_owned();
                },
                Verdict::Review,
            ),
            (
                "a subtitle of the source's",
                |_, theirs| theirs.title = "Emma\nA Novel".to_owned(),
                Verdict::Match,
            ),
            (
                "a common title",
                |ours, theirs| {
                    ours.titles = vec!["Poems".to_owned()];
                    theirs.title = "Poems".to_owned();
                },
                Verdict::Review,
            ),
            (
                "no author here",
                |ours, _| ours.creator = None,
                Verdict::Review,
            ),
            (
                "no author there",
                |_, theirs| theirs.creators.clear(),
                Verdict::Review,
            ),
            (
                "another author",
                |_, theirs| theirs.creators = vec![person("Kock, Paul de", "", "aut")],
                Verdict::No,
            ),
            (
                "a namesake",
                |_, theirs| theirs.creators = vec![person("Austen, Jane", "1900-1980", "aut")],
                Verdict::No,
            ),
            (
                "a name without dates",
                |ours, _| ours.creator = Some(person("Austen, Jane", "", "aut")),
                Verdict::Review,
            ),
            (
                "a name in another order",
                |ours, _| ours.creator = Some(person("Jane Austen", "1775-", "aut")),
                Verdict::Match,
            ),
            (
                "no language here",
                |ours, _| ours.language.clear(),
                Verdict::Review,
            ),
            (
                "another language",
                |_, theirs| theirs.languages = vec!["fre".to_owned()],
                Verdict::No,
            ),
            (
                "two languages",
                |_, theirs| theirs.languages = vec!["eng".to_owned(), "fre".to_owned()],
                Verdict::Review,
            ),
            (
                "a part there",
                |_, theirs| theirs.title = "Emma: Volume 1".to_owned(),
                Verdict::Review,
            ),
            (
                "the same part",
                |ours, theirs| {
                    ours.part = "Volume II".to_owned();
                    theirs.title = "Emma: Vol. 2 (of 3)".to_owned();
                },
                Verdict::Match,
            ),
            (
                "another part",
                |ours, theirs| {
                    ours.part = "3".to_owned();
                    theirs.title = "Emma: Vol. 2 (of 3)".to_owned();
                },
                Verdict::No,
            ),
            (
                "a shorter version",
                |_, theirs| theirs.title = "Emma: Abridged".to_owned(),
                Verdict::Review,
            ),
            (
                "a translator there",
                |_, theirs| theirs.creators.push(person("Roe, Ann", "", "trl")),
                Verdict::Review,
            ),
            (
                "another translator",
                |ours, theirs| {
                    ours.translators = vec![person("Poe, Bob", "", "trl")];
                    theirs.creators.push(person("Roe, Ann", "", "trl"));
                },
                Verdict::No,
            ),
        ];
        for (name, change, expected) in cases {
            let (mut ours, mut theirs) = (ours(), theirs());
            change(&mut ours, &mut theirs);
            let (verdict, checks) = compare(&ours, &theirs, false);
            assert_eq!(verdict, expected, "{name}: {checks:#?}");
        }
    }

    #[test]
    fn hints_from_others_only_lead_to_a_question() {
        let other = Facts {
            title: "Emma Woodhouse".to_owned(),
            ..theirs()
        };
        assert_eq!(compare(&ours(), &other, false).0, Verdict::No);
        assert_eq!(compare(&ours(), &other, true).0, Verdict::Review);
        // They can't excuse a conflict.
        let other = Facts {
            languages: vec!["ger".to_owned()],
            ..other
        };
        assert_eq!(compare(&ours(), &other, true).0, Verdict::No);
    }

    #[test]
    fn decisions_hold_while_the_facts_do() {
        let digest = theirs().digest(&ours());
        let mut files = theirs();
        files.files.push(Offer::default());
        assert_eq!(files.digest(&ours()), digest);
        assert_ne!(
            Facts {
                title: "Emma 2".to_owned(),
                ..theirs()
            }
            .digest(&ours()),
            digest
        );
        assert_ne!(
            theirs().digest(&Ours {
                language: String::new(),
                ..ours()
            }),
            digest
        );
    }

    #[test]
    fn numbers_of_parts_are_understood() {
        for (word, expected) in [
            ("3", Some(3)),
            ("iv", Some(4)),
            ("xxix", Some(29)),
            ("two", Some(2)),
            ("of", None),
            ("", None),
        ] {
            assert_eq!(number(word), expected, "{word}");
        }
        assert_eq!(
            title_key("Alice’s Adventures in Wonderland; Or, Something"),
            "alices adventures in wonderland"
        );
    }
}
