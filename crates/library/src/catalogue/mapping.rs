//! Converts between descriptions in BIBFRAME and the [`Record`] that forms and sources use.
//!
//! A form shows only part of a description. Saving it changes the statements behind the values that
//! were edited, and leaves everything else alone.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use diesel_async::AsyncPgConnection;
use oxrdf::{BlankNode, NamedNode, NamedOrBlankNode, Term, Triple};
use url::Url;
use uuid::Uuid;

use super::{
    Classification, Contributor, Field, Identifier, Provision, Record, Relation, Series, Subject,
    record::{normalize_isbn, normalize_lccn, primary, tidy_date},
};
use crate::{
    AppError,
    graph::{self, ChangeSet, Identity, Kind, State, Stored, entity_iri, local_id},
    rdf::{self, BF, BFLC, LANGUAGES, MADS, RELATORS, bf, iri, label, rdf_type, text},
    sql::sql,
};

const CARRIER: &str = "http://id.loc.gov/vocabulary/carriers/";
const CONTENT: &str = "http://id.loc.gov/vocabulary/contentTypes/";
const MEDIA: &str = "http://id.loc.gov/vocabulary/mediaTypes/";
const SUBJECT_SCHEME: &str = "http://id.loc.gov/vocabulary/subjectSchemes/";
const GENRE_SCHEME: &str = "http://id.loc.gov/vocabulary/genreFormSchemes/";
const CLASS_SCHEME: &str = "http://id.loc.gov/vocabulary/classSchemes/";
const SERIES: &str = "http://id.loc.gov/vocabulary/relationship/series";
const INVALID: &str = "http://id.loc.gov/vocabulary/mstatus/cancinv";

/// Kinds of agents and subjects with their classes
const CLASSES: [(&str, &str); 10] = [
    ("person", "Person"),
    ("family", "Family"),
    ("organization", "Organization"),
    ("jurisdiction", "Jurisdiction"),
    ("meeting", "Meeting"),
    ("place", "Place"),
    ("time", "Temporal"),
    ("title", "Hub"),
    ("genre", "GenreForm"),
    ("topic", "Topic"),
];
const IDENTIFIERS: [(&str, &str); 5] = [
    ("isbn", "Isbn"),
    ("issn", "Issn"),
    ("lccn", "Lccn"),
    ("oclc", "OclcNumber"),
    ("doi", "Doi"),
];
const CLASSIFICATIONS: [(&str, &str); 4] = [
    ("lcc", "ClassificationLcc"),
    ("ddc", "ClassificationDdc"),
    ("nlm", "ClassificationNlm"),
    ("udc", "ClassificationUdc"),
];
const PROVISION_CLASSES: [(&str, &str); 4] = [
    ("publication", "Publication"),
    ("distribution", "Distribution"),
    ("manufacture", "Manufacture"),
    ("production", "Production"),
];
/// Classes that follow from a content type or a carrier type
const MATERIALS: [(&str, &str); 14] = [
    ("txt", "Text"),
    ("tct", "Text"),
    ("cri", "Cartography"),
    ("ntm", "NotatedMusic"),
    ("prm", "Audio"),
    ("snd", "Audio"),
    ("spw", "Audio"),
    ("sti", "StillImage"),
    ("tdi", "MovingImage"),
    ("tdf", "Object"),
    ("cop", "Multimedia"),
    ("cod", "Dataset"),
    ("nc", "Print"),
    ("cr", "Electronic"),
];

fn of<'a>(list: &[(&'a str, &'a str)], code: &str) -> Option<&'a str> {
    list.iter()
        .find(|(known, _)| *known == code)
        .map(|(_, name)| *name)
}

/// Statements about a work and one of its editions, with those about what they refer to.
#[derive(Debug, Clone)]
pub struct Description {
    pub work: NamedNode,
    pub instance: Option<NamedNode>,
    statements: Vec<Stored>,
    by_subject: HashMap<NamedOrBlankNode, Vec<usize>>,
}

/// One value as the form shows it, with the statements behind it.
#[derive(Debug, Clone)]
struct Part {
    field: Field,
    text: String,
    /// The statement that leads to it
    link: Option<i64>,
    /// Everything that only exists for it, including the link
    own: Vec<i64>,
}

fn by_owner(statements: Vec<Stored>) -> HashMap<String, Vec<Stored>> {
    let mut owners: HashMap<String, Vec<Stored>> = HashMap::new();
    for stored in statements {
        let owner = stored.owner.clone().unwrap_or_default();
        owners.entry(owner).or_default().push(stored);
    }
    owners
}

impl Description {
    pub fn new(work: NamedNode, instance: Option<NamedNode>, statements: Vec<Stored>) -> Self {
        let mut by_subject: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, stored) in statements.iter().enumerate() {
            by_subject
                .entry(stored.quad.subject.clone())
                .or_default()
                .push(i);
        }
        Self {
            work,
            instance,
            statements,
            by_subject,
        }
    }

    /// Reads what is accepted about a work and an edition of it.
    pub async fn load(
        conn: &mut AsyncPgConnection,
        origin: &Url,
        work: &str,
        instance: Option<&str>,
    ) -> Result<Self, AppError> {
        let wanted = [(work.to_owned(), instance.map(str::to_owned))];
        let mut found = Self::load_all(conn, origin, &wanted).await?;
        found.pop().ok_or(AppError::NotFound)
    }

    /// Reads what is accepted about several works, each with one of its editions, in that order.
    pub async fn load_all(
        conn: &mut AsyncPgConnection,
        origin: &Url,
        wanted: &[(String, Option<String>)],
    ) -> Result<Vec<Self>, AppError> {
        let owners: BTreeSet<&String> = wanted
            .iter()
            .flat_map(|(work, instance)| [Some(work), instance.as_ref()])
            .flatten()
            .collect();
        let owners: Vec<String> = owners.into_iter().cloned().collect();
        let mut known = by_owner(graph::load(conn, &owners).await?);
        let links = |stored: &Stored| match &stored.quad.object {
            Term::NamedNode(node) => local_id(origin, node.as_str()).map(str::to_owned),
            _ => None,
        };
        let linked: BTreeSet<String> = known
            .values()
            .flatten()
            .filter_map(links)
            .filter(|id| !known.contains_key(id))
            .collect();
        let linked: Vec<String> = linked.into_iter().collect();
        known.extend(by_owner(graph::load(conn, &linked).await?));
        let node = |id: &str| NamedNode::new_unchecked(entity_iri(origin, id));
        let about = |id: &String| known.get(id).map_or(&[][..], Vec::as_slice);
        Ok(wanted
            .iter()
            .map(|(work, instance)| {
                let mut owners: Vec<&String> = [Some(work), instance.as_ref()]
                    .into_iter()
                    .flatten()
                    .collect();
                let linked: BTreeSet<String> = owners
                    .iter()
                    .flat_map(|id| about(id))
                    .filter_map(links)
                    .filter(|id| !owners.contains(&id))
                    .collect();
                owners.extend(&linked);
                let mut statements: Vec<Stored> =
                    owners.iter().flat_map(|id| about(id)).cloned().collect();
                statements.sort_by_key(|stored| stored.id);
                Self::new(node(work), instance.as_deref().map(node), statements)
            })
            .collect())
    }

    fn about<'a>(&'a self, node: &NamedOrBlankNode) -> impl Iterator<Item = &'a Stored> + use<'a> {
        let indexes = self.by_subject.get(node).map_or(&[][..], Vec::as_slice);
        indexes.iter().filter_map(|i| self.statements.get(*i))
    }

    fn with<'a>(
        &'a self,
        node: &NamedOrBlankNode,
        predicate: &'a NamedNode,
    ) -> impl Iterator<Item = &'a Stored> + use<'a> {
        self.about(node)
            .filter(move |stored| stored.quad.predicate == *predicate)
    }

    fn literal(&self, node: &NamedOrBlankNode, predicate: &NamedNode) -> Option<&Stored> {
        self.about(node).find(|stored| {
            stored.quad.predicate == *predicate && matches!(stored.quad.object, Term::Literal(_))
        })
    }

    fn value(&self, node: &NamedOrBlankNode, predicate: &NamedNode) -> String {
        self.literal(node, predicate).map_or_default(lexical)
    }

    fn classes(&self, node: &NamedOrBlankNode) -> Vec<String> {
        let type_ = rdf_type();
        self.with(node, &type_)
            .filter_map(|stored| match &stored.quad.object {
                Term::NamedNode(class) => class.as_str().strip_prefix(BF).map(str::to_owned),
                _ => None,
            })
            .collect()
    }

    fn has_class(&self, node: &NamedOrBlankNode, class: &str) -> bool {
        self.classes(node).iter().any(|known| known == class)
    }

    /// What to call something: its label, or else its title.
    fn name(&self, node: &NamedOrBlankNode) -> String {
        for predicate in [label(), iri(MADS, "authoritativeLabel"), bf("code")] {
            let value = self.value(node, &predicate);
            if !value.is_empty() {
                return value;
            }
        }
        let titles = bf("title");
        self.with(node, &titles)
            .filter_map(|stored| resource(&stored.quad.object))
            .map(|title| self.value(&title, &bf("mainTitle")))
            .find(|title| !title.is_empty())
            .unwrap_or_default()
    }

    /// A statement and everything that is only reachable through it.
    fn subtree(&self, link: &Stored) -> Vec<i64> {
        let mut ids = vec![link.id];
        let mut seen = HashSet::new();
        let mut queue = vec![link.quad.object.clone()];
        while let Some(Term::BlankNode(node)) = queue.pop() {
            if !seen.insert(node.clone()) {
                continue;
            }
            let object = Term::from(node.clone());
            let shared = self
                .statements
                .iter()
                .any(|stored| stored.quad.object == object && !ids.contains(&stored.id));
            if shared {
                continue;
            }
            for stored in self.about(&node.into()) {
                ids.push(stored.id);
                if matches!(stored.quad.object, Term::BlankNode(_)) {
                    queue.push(stored.quad.object.clone());
                }
            }
        }
        ids
    }

    fn work_node(&self) -> NamedOrBlankNode {
        self.work.clone().into()
    }

    /// The title that isn't a variant.
    fn title(&self, of: &NamedOrBlankNode) -> Option<(&Stored, NamedOrBlankNode)> {
        let titles = bf("title");
        let found = self.with(of, &titles).find_map(|link| {
            let node = resource(&link.quad.object)?;
            let proper = self.classes(&node).iter().all(|class| class == "Title");
            proper.then_some((link.id, node))
        });
        let (id, node) = found?;
        let link = self.statements.iter().find(|stored| stored.id == id)?;
        Some((link, node))
    }

    fn main_title(&self, node: &NamedOrBlankNode) -> Option<&Stored> {
        self.literal(node, &bf("mainTitle"))
            .or_else(|| self.literal(node, &label()))
    }

    /// The first publication.
    fn publication(&self, of: &NamedOrBlankNode) -> Option<(i64, NamedOrBlankNode)> {
        let activities = bf("provisionActivity");
        self.with(of, &activities).find_map(|link| {
            let node = resource(&link.quad.object)?;
            self.has_class(&node, "Publication")
                .then_some((link.id, node))
        })
    }

    /// Place, name and date of a publication or the like, with the statement that holds each.
    fn provision(&self, node: &NamedOrBlankNode) -> [(String, Vec<i64>); 3] {
        let part = |simple: &str, property: &str| {
            if let Some(stored) = self.literal(node, &iri(BFLC, simple)) {
                return (lexical(stored), vec![stored.id]);
            }
            let property = bf(property);
            if let Some(stored) = self.literal(node, &property) {
                return (lexical(stored), vec![stored.id]);
            }
            let found = self.with(node, &property).find_map(|link| {
                let name = self.name(&resource(&link.quad.object)?);
                (!name.is_empty()).then(|| (name, self.subtree(link)))
            });
            found.unwrap_or_default()
        };
        let (date, mut dates) = part("simpleDate", "date");
        let date_property = bf("date");
        dates.extend(self.with(node, &date_property).map(|stored| stored.id));
        dates.dedup();
        [
            part("simplePlace", "place"),
            part("simpleAgent", "agent"),
            (tidy_date(&date), dates),
        ]
    }

    /// Everything that a form can show.
    fn parts(&self) -> Vec<Part> {
        let mut parts = Vec::new();
        let work = self.work_node();
        self.title_parts(&work, &mut parts);
        self.agents(&work, Field::Contributors, &mut parts);
        self.links(&work, &mut parts);
        let instance = self.instance.clone().map(NamedOrBlankNode::from);
        if let Some(instance) = &instance {
            self.edition_parts(instance, &mut parts);
        }
        // Libraries record series for the work as well as for the edition.
        for node in [Some(&work), instance.as_ref()].into_iter().flatten() {
            self.series(node, &mut parts);
        }
        // What the form couldn't read back isn't shown, so that saving the form can't change it.
        parts.retain_mut(|part| match canonical(part.field, &part.text) {
            Some(text) if !text.is_empty() => {
                part.text = text;
                true
            }
            _ => false,
        });
        parts
    }

    fn single(&self, node: &NamedOrBlankNode, field: Field, name: &str, parts: &mut Vec<Part>) {
        let property = bf(name);
        for link in self.with(node, &property) {
            let text = match resource(&link.quad.object) {
                Some(object) => self.name(&object),
                None => lexical(link),
            };
            if !text.is_empty() {
                parts.push(Part {
                    field,
                    text,
                    link: Some(link.id),
                    own: self.subtree(link),
                });
                return;
            }
        }
    }

    fn title_parts(&self, work: &NamedOrBlankNode, parts: &mut Vec<Part>) {
        let mut push = |field, text: String| {
            parts.push(Part {
                field,
                text,
                link: None,
                own: Vec::new(),
            });
        };
        if let Some((_, node)) = self.title(work) {
            if let Some(main) = self.main_title(&node) {
                push(Field::Title, lexical(main));
                push(Field::TitleLanguage, language_of(main));
            }
            push(Field::Subtitle, self.value(&node, &bf("subtitle")));
            push(Field::PartNumber, self.value(&node, &bf("partNumber")));
            push(Field::PartName, self.value(&node, &bf("partName")));
        }
        let titles = bf("title");
        let main = self.title(work).map(|(link, _)| link.id);
        for link in self.with(work, &titles) {
            let Some(node) = resource(&link.quad.object) else {
                continue;
            };
            if Some(link.id) == main {
                continue;
            }
            if let Some(text) = self.main_title(&node) {
                parts.push(Part {
                    field: Field::VariantTitles,
                    text: lexical(text),
                    link: Some(link.id),
                    own: self.subtree(link),
                });
            }
        }
    }

    fn agents(&self, of: &NamedOrBlankNode, field: Field, parts: &mut Vec<Part>) {
        let contributions = bf("contribution");
        for link in self.with(of, &contributions) {
            let Some(node) = resource(&link.quad.object) else {
                continue;
            };
            let agents = bf("agent");
            let agent = self
                .with(&node, &agents)
                .find_map(|link| resource(&link.quad.object));
            let Some(agent) = agent else {
                continue;
            };
            let roles = bf("role");
            let role = self.with(&node, &roles).find_map(|link| {
                let Term::NamedNode(role) = &link.quad.object else {
                    return None;
                };
                let code = role.as_str().strip_prefix(RELATORS)?;
                Some(code.to_owned())
            });
            let contributor = Contributor {
                role: role.unwrap_or_else(|| "ctb".to_owned()),
                primary: field == Field::Contributors
                    && self.has_class(&node, "PrimaryContribution"),
                ..self.contributor(&agent)
            };
            let mut record = Record::default();
            record.contributors.push(contributor);
            parts.push(Part {
                field,
                text: record.get(Field::Contributors),
                link: Some(link.id),
                own: self.subtree(link),
            });
        }
    }

    fn contributor(&self, agent: &NamedOrBlankNode) -> Contributor {
        let classes = self.classes(agent);
        let kind = CLASSES
            .iter()
            .take(5)
            .find(|(_, class)| classes.iter().any(|known| known == class))
            .map_or("person", |(kind, _)| kind);
        let heading = self.name(agent);
        let (name, dates) = if kind == "person" {
            split_dates(&heading)
        } else {
            (heading.as_str(), "")
        };
        Contributor {
            kind: kind.to_owned(),
            name: name.to_owned(),
            dates: dates.to_owned(),
            uri: self.authority(agent),
            ..Contributor::default()
        }
    }

    /// The address of the authority record for an agent or a subject.
    fn authority(&self, node: &NamedOrBlankNode) -> String {
        let identified = iri(MADS, "isIdentifiedByAuthority");
        let stated = self
            .with(node, &identified)
            .find_map(|link| match &link.quad.object {
                Term::NamedNode(node) => Some(normalize_authority(node.as_str())),
                _ => None,
            });
        stated.unwrap_or_else(|| match node {
            // In someone else's description, the address is the authority's own.
            NamedOrBlankNode::NamedNode(node)
                if [
                    "id.loc.gov",
                    "www.wikidata.org",
                    "openlibrary.org",
                    "viaf.org",
                ]
                .iter()
                .any(|host| node.as_str().split('/').nth(2) == Some(host)) =>
            {
                normalize_authority(node.as_str())
            }
            _ => String::new(),
        })
    }

    fn codes(
        &self,
        of: &NamedOrBlankNode,
        name: &str,
        prefix: &str,
        field: Field,
        parts: &mut Vec<Part>,
    ) {
        let property = bf(name);
        for link in self.with(of, &property) {
            if let Term::NamedNode(node) = &link.quad.object
                && let Some(code) = node.as_str().strip_prefix(prefix)
            {
                parts.push(Part {
                    field,
                    text: code.to_owned(),
                    link: Some(link.id),
                    own: vec![link.id],
                });
            }
        }
    }

    fn links(&self, work: &NamedOrBlankNode, parts: &mut Vec<Part>) {
        self.single(work, Field::Hub, "expressionOf", parts);
        self.codes(work, "language", LANGUAGES, Field::Languages, parts);
        self.codes(work, "content", CONTENT, Field::Contents, parts);
        self.single(work, Field::Summary, "summary", parts);
        for (name, is_genre) in [("subject", false), ("genreForm", true)] {
            let property = bf(name);
            for link in self.with(work, &property) {
                let Some(node) = resource(&link.quad.object) else {
                    continue;
                };
                let classes = self.classes(&node);
                let kind = CLASSES
                    .iter()
                    .find(|(_, class)| classes.iter().any(|known| known == class))
                    .map_or("topic", |(kind, _)| kind);
                let uri = self.authority(&node);
                let mut record = Record::default();
                record.subjects.push(Subject {
                    kind: if is_genre { "genre" } else { kind }.to_owned(),
                    scheme: self.scheme(&node, &uri),
                    term: self.name(&node),
                    uri,
                });
                parts.push(Part {
                    field: Field::Subjects,
                    text: record.get(Field::Subjects),
                    link: Some(link.id),
                    own: self.subtree(link),
                });
            }
        }
        // In the order they were added, whichever of the two they are.
        let start = parts.iter().position(|part| part.field == Field::Subjects);
        if let Some(subjects) = start.and_then(|start| parts.get_mut(start..)) {
            subjects.sort_by_key(|part| part.link.map(rank));
        }
        let classifications = bf("classification");
        for link in self.with(work, &classifications) {
            let Some(node) = resource(&link.quad.object) else {
                continue;
            };
            let known = CLASSIFICATIONS
                .iter()
                .find(|(_, class)| self.has_class(&node, class))
                .map(|(scheme, _)| (*scheme).to_owned());
            let mut record = Record::default();
            record.classifications.push(Classification {
                scheme: known.unwrap_or_else(|| self.scheme(&node, "")),
                class: self
                    .value(&node, &bf("classificationPortion"))
                    .replace('/', ""),
                item: self.value(&node, &bf("itemPortion")),
            });
            parts.push(Part {
                field: Field::Classifications,
                text: record.get(Field::Classifications),
                link: Some(link.id),
                own: self.subtree(link),
            });
        }
        for (relationship, ..) in super::record::RELATIONSHIPS {
            let property = bf(relationship);
            for link in self.with(work, &property) {
                let Some(node) = resource(&link.quad.object) else {
                    continue;
                };
                let id = match &node {
                    NamedOrBlankNode::NamedNode(node) => node
                        .as_str()
                        .rsplit("/id/")
                        .next()
                        .filter(|id| id.starts_with('w')),
                    NamedOrBlankNode::BlankNode(_) => None,
                };
                let mut record = Record::default();
                record.relations.push(Relation {
                    relationship: (*relationship).to_owned(),
                    title: self.name(&node),
                    work: id.map(str::to_owned),
                });
                parts.push(Part {
                    field: Field::Relations,
                    text: record.get(Field::Relations),
                    link: Some(link.id),
                    own: self.subtree(link),
                });
            }
        }
    }

    /// The code of the vocabulary that a subject or class comes from.
    fn scheme(&self, node: &NamedOrBlankNode, uri: &str) -> String {
        let sources = bf("source");
        let found = self.with(node, &sources).find_map(|link| {
            if let Term::NamedNode(source) = &link.quad.object {
                let source = source.as_str();
                for prefix in [SUBJECT_SCHEME, GENRE_SCHEME, CLASS_SCHEME] {
                    if let Some(code) = source.strip_prefix(prefix) {
                        return Some(code.to_owned());
                    }
                }
                return None;
            }
            let code = self.name(&resource(&link.quad.object)?);
            (!code.is_empty() && !code.contains(' ')).then_some(code)
        });
        let by_address = [
            ("/authorities/subjects/", "lcsh"),
            ("/authorities/names/", "naf"),
            ("/authorities/genreForms/", "lcgft"),
            ("wikidata.org/", "wikidata"),
        ];
        found
            .or_else(|| {
                let known = by_address.iter().find(|(path, _)| uri.contains(path));
                known.map(|(_, scheme)| (*scheme).to_owned())
            })
            .unwrap_or_else(|| "local".to_owned())
    }

    fn edition_parts(&self, instance: &NamedOrBlankNode, parts: &mut Vec<Part>) {
        let slot = |field, text: String| Part {
            field,
            text,
            link: None,
            own: Vec::new(),
        };
        let words = |of: &NamedOrBlankNode| {
            self.title(of).map(|(_, node)| {
                let main = self.main_title(&node).map_or_default(lexical);
                let title = Record {
                    title: main,
                    part_number: self.value(&node, &bf("partNumber")),
                    part_name: self.value(&node, &bf("partName")),
                    ..Record::default()
                };
                (title.full_title(), self.value(&node, &bf("subtitle")))
            })
        };
        if let Some((title, subtitle)) = words(instance)
            && words(&self.work_node()) != Some((title.clone(), subtitle.clone()))
        {
            parts.push(slot(Field::EditionTitle, title));
            parts.push(slot(Field::EditionSubtitle, subtitle));
        }
        self.agents(instance, Field::EditionContributors, parts);
        self.single(
            instance,
            Field::Responsibility,
            "responsibilityStatement",
            parts,
        );
        self.single(instance, Field::Edition, "editionStatement", parts);
        self.single(instance, Field::Copyright, "copyrightDate", parts);
        self.single(instance, Field::Extent, "extent", parts);
        let first = self.publication(instance);
        if let Some((_, node)) = &first {
            let [place, agent, date] = self.provision(node);
            parts.push(slot(Field::Place, place.0));
            parts.push(slot(Field::Publisher, agent.0));
            parts.push(slot(Field::Published, date.0));
        }
        let activities = bf("provisionActivity");
        for link in self.with(instance, &activities) {
            let Some(node) = resource(&link.quad.object) else {
                continue;
            };
            if first.as_ref().is_some_and(|(id, _)| *id == link.id) {
                continue;
            }
            let kind = PROVISION_CLASSES
                .iter()
                .find(|(_, class)| self.has_class(&node, class));
            let [place, agent, date] = self.provision(&node);
            let mut record = Record::default();
            record.provisions.push(Provision {
                kind: kind.map_or("", |(kind, _)| kind).to_owned(),
                place: place.0,
                agent: agent.0,
                date: date.0,
            });
            parts.push(Part {
                field: Field::Provisions,
                text: record.get(Field::Provisions),
                link: Some(link.id),
                own: self.subtree(link),
            });
        }
        self.codes(instance, "carrier", CARRIER, Field::Carriers, parts);
        let identifiers = bf("identifiedBy");
        for link in self.with(instance, &identifiers) {
            let Some(node) = resource(&link.quad.object) else {
                continue;
            };
            let known = IDENTIFIERS
                .iter()
                .find(|(_, class)| self.has_class(&node, class));
            let scheme = match known {
                Some((scheme, _)) => scheme,
                None if self.source_name(&node) == "Open Library" => "openlibrary",
                None => continue,
            };
            let statuses = bf("status");
            let invalid = self.with(&node, &statuses).any(|link| {
                matches!(&link.quad.object, Term::NamedNode(status)
                    if status.as_str().ends_with("/cancinv") || status.as_str().ends_with("/incorrect"))
            });
            let mut record = Record::default();
            record.identifiers.push(Identifier {
                scheme: (*scheme).to_owned(),
                value: self.value(&node, &iri(rdf::RDF, "value")).trim().to_owned(),
                qualifier: self.value(&node, &bf("qualifier")),
                invalid,
            });
            parts.push(Part {
                field: Field::Identifiers,
                text: record.get(Field::Identifiers),
                link: Some(link.id),
                own: self.subtree(link),
            });
        }
    }

    fn source_name(&self, node: &NamedOrBlankNode) -> String {
        let sources = bf("source");
        self.with(node, &sources)
            .filter_map(|link| resource(&link.quad.object))
            .map(|source| self.name(&source))
            .next()
            .unwrap_or_default()
    }

    fn series(&self, of: &NamedOrBlankNode, parts: &mut Vec<Part>) {
        let (relations, relationship, associated) =
            (bf("relation"), bf("relationship"), bf("associatedResource"));
        for link in self.with(of, &relations) {
            let Some(node) = resource(&link.quad.object) else {
                continue;
            };
            let is_series = self.with(&node, &relationship).any(|link| {
                matches!(&link.quad.object, Term::NamedNode(kind) if kind.as_str().ends_with("/series"))
            });
            let series = self
                .with(&node, &associated)
                .find_map(|link| resource(&link.quad.object));
            if let (true, Some(series)) = (is_series, series) {
                let mut record = Record::default();
                record.series.push(Series {
                    title: self.name(&series),
                    number: self.value(&node, &bf("seriesEnumeration")),
                });
                parts.push(Part {
                    field: Field::Series,
                    text: record.get(Field::Series),
                    link: Some(link.id),
                    own: self.subtree(link),
                });
            }
        }
    }

    /// The description as a form shows it.
    pub fn record(&self) -> Record {
        let mut lines: BTreeMap<&str, (Field, Vec<String>)> = BTreeMap::new();
        for part in self.parts() {
            let (_, lines) = lines
                .entry(part.field.key())
                .or_insert((part.field, Vec::new()));
            if !lines.contains(&part.text) {
                lines.push(part.text);
            }
        }
        let mut record = Record::default();
        for (field, lines) in lines.into_values() {
            let separator = if field.is_codes() { " " } else { "\n" };
            // Each line was read back already.
            let _ = record.set(field, &lines.join(separator));
        }
        for contributor in record
            .contributors
            .iter_mut()
            .chain(&mut record.edition_contributors)
        {
            contributor.display_name = display_name(&contributor.kind, &contributor.name);
        }
        record
    }

    /// Statements that describe the work and the edition themselves, which a copy of this description
    /// needs.
    pub fn statements(&self) -> &[Stored] {
        &self.statements
    }
}

fn resource(term: &Term) -> Option<NamedOrBlankNode> {
    match term {
        Term::NamedNode(node) => Some(node.clone().into()),
        Term::BlankNode(node) => Some(node.clone().into()),
        Term::Literal(_) => None,
    }
}

/// Orders statements by when they were added. The IDs of those that aren't saved yet count down.
fn rank(id: i64) -> (bool, i64) {
    (id < 0, id.abs())
}

fn lexical(stored: &Stored) -> String {
    match &stored.quad.object {
        Term::Literal(literal) => literal.value().to_owned(),
        _ => String::new(),
    }
}

fn language_of(stored: &Stored) -> String {
    match &stored.quad.object {
        Term::Literal(literal) => literal.language().unwrap_or_default().to_owned(),
        _ => String::new(),
    }
}

/// A value in the exact form that a form would have, or nothing if it can't be in one.
fn canonical(field: Field, text: &str) -> Option<String> {
    let mut record = Record::default();
    record.set(field, text).ok()?;
    Some(record.get(field))
}

/// What makes two lines the same value.
fn key(field: Field, line: &str) -> String {
    if field == Field::Relations {
        let parts: Vec<_> = line.split('|').map(str::trim).collect();
        // The title of a work that the library has can change meanwhile.
        if let [relationship, _, id] = parts.as_slice() {
            return format!("{relationship} | | {id}");
        }
    }
    line.to_owned()
}

/// Separates a person's dates from the name, such as in `Austen, Jane, 1775-1817`.
pub fn split_dates(heading: &str) -> (&str, &str) {
    if let Some((name, dates)) = heading.rsplit_once(", ") {
        let start = dates.trim_start_matches(['-', '‑', '–']);
        let words = [
            "active",
            "approximately",
            "born",
            "died",
            "ca.",
            "b.",
            "d.",
            "fl.",
        ];
        let dated = start.starts_with(|c: char| c.is_ascii_digit())
            || words.iter().any(|word| start.starts_with(word));
        if dated && dates.contains(|c: char| c.is_ascii_digit()) {
            return (name, dates);
        }
    }
    (heading, "")
}

/// A person's name in the order that people say it.
pub fn display_name(kind: &str, name: &str) -> String {
    if kind != "person" {
        return name.to_owned();
    }
    let plain = name.split(" (").next().unwrap_or(name);
    match plain.split(", ").collect::<Vec<_>>().as_slice() {
        [family, given] => format!("{given} {family}"),
        [family, given, title] => format!("{given} {family}, {title}"),
        _ => plain.to_owned(),
    }
}

/// One address for an authority record, whichever way a source writes it.
pub fn normalize_authority(uri: &str) -> String {
    let uri = uri
        .trim()
        .trim_end_matches(".html")
        .trim_end_matches(".json");
    let uri = uri.replacen("https://id.loc.gov/", "http://id.loc.gov/", 1);
    let uri = uri.replacen(
        "http://id.loc.gov/rwo/agents/",
        "http://id.loc.gov/authorities/names/",
        1,
    );
    uri.replacen(
        "https://www.wikidata.org/wiki/",
        "http://www.wikidata.org/entity/",
        1,
    )
}

/// Which catalogue an address belongs to.
pub fn provider_of(uri: &str) -> &'static str {
    match uri.split('/').nth(2).unwrap_or_default() {
        "id.loc.gov" => "lc",
        "www.wikidata.org" => "wikidata",
        "openlibrary.org" => "openlibrary",
        _ => "other",
    }
}

/// The class for a kind of agent or subject.
pub fn class_of(kind: &str) -> NamedNode {
    bf(of(&CLASSES, kind).unwrap_or("Topic"))
}

/// Writes changes to a description.
pub struct Editor<'a> {
    pub conn: &'a mut AsyncPgConnection,
    pub origin: &'a Url,
    pub change: &'a mut ChangeSet,
    /// Agents, subjects, series and hubs that are added by this change
    new: HashMap<(Kind, String, String), NamedNode>,
}

impl<'a> Editor<'a> {
    /// Locks the lists of names, so that nobody adds the same one meanwhile.
    pub async fn start(
        conn: &'a mut AsyncPgConnection,
        origin: &'a Url,
        change: &'a mut ChangeSet,
    ) -> Result<Self, AppError> {
        sql("SELECT pg_advisory_xact_lock(7236402)")
            .run(conn)
            .await?;
        Ok(Self {
            conn,
            origin,
            change,
            new: HashMap::new(),
        })
    }

    fn node(&self, id: &str) -> NamedNode {
        NamedNode::new_unchecked(entity_iri(self.origin, id))
    }

    /// Changes a description from what its form shows to `wanted`, in these fields.
    ///
    /// Statements with IDs below zero aren't saved yet. They are added, unless they get replaced.
    #[expect(
        clippy::too_many_lines,
        reason = "one step after another, in one transaction"
    )]
    pub async fn edit(
        &mut self,
        description: &Description,
        wanted: &Record,
        fields: &[Field],
    ) -> Result<(), AppError> {
        let old = description.record();
        let parts = description.parts();
        let mut removed: HashSet<i64> = HashSet::new();
        let changed = |field: Field| fields.contains(&field) && old.get(field) != wanted.get(field);
        let owner = |node: &NamedNode| {
            local_id(self.origin, node.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        let work = owner(&description.work);
        let instance = description.instance.as_ref().map(owner);
        let work_node = description.work_node();

        // Titles first, because everything is listed in the order it was added.
        let title_fields = [
            Field::Title,
            Field::TitleLanguage,
            Field::Subtitle,
            Field::PartNumber,
            Field::PartName,
        ];
        let proper = |record: &Record| {
            [
                record.title.clone(),
                record.subtitle.clone(),
                record.part_number.clone(),
                record.part_name.clone(),
            ]
        };
        let mut merged = old.clone();
        for field in fields {
            merged.copy(*field, wanted);
        }
        let language_changed = old.title_language != merged.title_language;
        if title_fields.iter().any(|field| changed(*field)) {
            let words = proper(&merged);
            let triples = title(
                description,
                &work_node,
                &words,
                &merged.title_language,
                language_changed,
                &mut removed,
            );
            self.change.state(&work, triples);
        }
        if let (Some(id), Some(node)) = (&instance, &description.instance) {
            let node = NamedOrBlankNode::from(node.clone());
            let words = |record: &Record| {
                if record.edition_title.is_empty() {
                    proper(record)
                } else {
                    let empty = String::new;
                    [
                        record.edition_title.clone(),
                        record.edition_subtitle.clone(),
                        empty(),
                        empty(),
                    ]
                }
            };
            let missing = description.title(&node).is_none();
            if words(&old) != words(&merged) || language_changed || missing {
                let triples = title(
                    description,
                    &node,
                    &words(&merged),
                    &merged.title_language,
                    language_changed,
                    &mut removed,
                );
                self.change.state(id, triples);
            }
            if [Field::Publisher, Field::Place, Field::Published]
                .into_iter()
                .any(changed)
            {
                let triples = publication(description, &node, &old, &merged, &mut removed);
                self.change.state(id, triples);
            }
        }

        for field in fields {
            if title_fields.contains(field) || field.is_slot() || !changed(*field) {
                continue;
            }
            let (id, node) = if Field::WORK.contains(field) {
                (work.clone(), work_node.clone())
            } else {
                let (Some(id), Some(node)) = (&instance, &description.instance) else {
                    continue;
                };
                (id.clone(), node.clone().into())
            };
            self.lines(
                description,
                &parts,
                *field,
                wanted,
                &id,
                &node,
                &mut removed,
            )
            .await?;
        }
        if changed(Field::Contents) {
            self.material(
                description,
                &work,
                &work_node,
                &old.contents,
                &merged.contents,
                &mut removed,
            );
        }
        if let (Some(id), Some(node), true) =
            (&instance, &description.instance, changed(Field::Carriers))
        {
            let node = node.clone().into();
            self.material(
                description,
                id,
                &node,
                &old.carriers,
                &merged.carriers,
                &mut removed,
            );
            let media = |carriers: &[String]| -> HashSet<&'static str> {
                let codes = carriers
                    .iter()
                    .filter_map(|code| super::record::media(code));
                codes.map(|(code, _)| code).collect()
            };
            let (before, after) = (media(&old.carriers), media(&merged.carriers));
            let property = bf("media");
            for link in description.with(&node, &property) {
                if before
                    .difference(&after)
                    .any(|c| is(&link.quad.object, MEDIA, c))
                {
                    removed.insert(link.id);
                }
            }
            for code in after.difference(&before) {
                let media = iri(MEDIA, code);
                self.change
                    .state(id, [Triple::new(node.clone(), bf("media"), media)]);
            }
        }
        self.change
            .remove
            .extend(removed.iter().filter(|id| **id > 0));
        for stored in &description.statements {
            if stored.id < 0 && !removed.contains(&stored.id) {
                let owner = stored.owner.clone().unwrap_or_default();
                self.change.state(&owner, [stored.triple()]);
            }
        }
        Ok(())
    }

    /// Changes a field with one value per line.
    #[expect(clippy::too_many_arguments, reason = "only called from `edit`")]
    async fn lines(
        &mut self,
        description: &Description,
        parts: &[Part],
        field: Field,
        wanted: &Record,
        id: &str,
        node: &NamedOrBlankNode,
        removed: &mut HashSet<i64>,
    ) -> Result<(), AppError> {
        let text = wanted.get(field);
        let separator = if field.is_codes() { ' ' } else { '\n' };
        let lines: Vec<&str> = if matches!(field, Field::Summary) {
            vec![text.as_str()]
        } else {
            text.split(separator).collect()
        };
        let lines: Vec<&str> = lines.into_iter().filter(|line| !line.is_empty()).collect();
        let keys: Vec<String> = lines.iter().map(|line| key(field, line)).collect();
        let mut old: Vec<&Part> = parts.iter().filter(|part| part.field == field).collect();
        old.retain(|part| {
            let kept = keys.contains(&key(field, &part.text));
            if !kept {
                removed.extend(&part.own);
            }
            kept
        });
        // Values are shown in the order of their links. Once one is out of order, the links after it
        // are made again. What they lead to stays as it is.
        let mut last = (false, i64::MIN);
        let mut in_order = true;
        for (i, line) in lines.iter().enumerate() {
            let mut same = old
                .iter()
                .filter(|part| keys.get(i) == Some(&key(field, &part.text)));
            let Some(part) = same.next() else {
                let position = i;
                in_order = false;
                let triples = self.value(field, wanted, line, position, node).await?;
                self.change.state(id, triples);
                continue;
            };
            let link = part.link.and_then(|link| {
                description
                    .statements
                    .iter()
                    .find(|stored| stored.id == link)
            });
            let Some(link) = link else { continue };
            if in_order && rank(link.id) > last {
                last = rank(link.id);
            } else if link.owner.as_deref() == Some(id) {
                in_order = false;
                removed.insert(link.id);
                self.change.state(id, [link.triple()]);
            }
        }
        Ok(())
    }

    /// Adds and removes the classes that follow from content or carrier types.
    fn material(
        &mut self,
        description: &Description,
        id: &str,
        node: &NamedOrBlankNode,
        old: &[String],
        new: &[String],
        removed: &mut HashSet<i64>,
    ) {
        let classes = |codes: &[String]| -> HashSet<&'static str> {
            codes
                .iter()
                .filter_map(|code| of(&MATERIALS, code))
                .collect()
        };
        let (before, after) = (classes(old), classes(new));
        let type_ = rdf_type();
        for link in description.with(node, &type_) {
            if before
                .difference(&after)
                .any(|class| is(&link.quad.object, BF, class))
            {
                removed.insert(link.id);
            }
        }
        for class in after.difference(&before) {
            if !description.has_class(node, class) {
                self.change
                    .state(id, [Triple::new(node.clone(), rdf_type(), bf(class))]);
            }
        }
    }

    /// The statements for one value of a field.
    #[expect(clippy::too_many_lines, reason = "one list of cases")]
    #[expect(
        clippy::similar_names,
        reason = "these are the words that the catalogue uses"
    )]
    async fn value(
        &mut self,
        field: Field,
        record: &Record,
        line: &str,
        position: usize,
        of: &NamedOrBlankNode,
    ) -> Result<Vec<Triple>, AppError> {
        let node = BlankNode::default();
        let link = |name: &str| Triple::new(of.clone(), bf(name), node.clone());
        let is_a = |class: &str| Triple::new(node.clone(), rdf_type(), bf(class));
        let with =
            |name: &str, value: &str| Triple::new(node.clone(), bf(name), rdf::text(value, ""));
        let labelled = |value: &str| Triple::new(node.clone(), label(), text(value, ""));
        Ok(match field {
            Field::VariantTitles => {
                vec![link("title"), is_a("VariantTitle"), with("mainTitle", line)]
            }
            Field::Summary => vec![link("summary"), is_a("Summary"), labelled(line)],
            Field::Extent => vec![link("extent"), is_a("Extent"), labelled(line)],
            Field::Responsibility => vec![literal(of, "responsibilityStatement", line)],
            Field::Edition => vec![literal(of, "editionStatement", line)],
            Field::Copyright => vec![literal(of, "copyrightDate", line)],
            Field::Languages => vec![Triple::new(
                of.clone(),
                bf("language"),
                iri(LANGUAGES, line),
            )],
            Field::Contents => vec![Triple::new(of.clone(), bf("content"), iri(CONTENT, line))],
            Field::Carriers => vec![Triple::new(of.clone(), bf("carrier"), iri(CARRIER, line))],
            Field::Hub => {
                let main = primary(&record.contributors).and_then(|i| record.contributors.get(i));
                let agent = match main {
                    Some(main) => Some(self.agent(main).await?),
                    None => None,
                };
                let hub = self.hub(line, agent).await?;
                vec![Triple::new(of.clone(), bf("expressionOf"), hub)]
            }
            Field::Contributors | Field::EditionContributors => {
                let list = if field == Field::Contributors {
                    &record.contributors
                } else {
                    &record.edition_contributors
                };
                let Some(contributor) = list.get(position) else {
                    return Ok(Vec::new());
                };
                let agent = self.agent(contributor).await?;
                let mut triples = vec![link("contribution"), is_a("Contribution")];
                if field == Field::Contributors && primary(list) == Some(position) {
                    triples.push(is_a("PrimaryContribution"));
                }
                triples.push(Triple::new(node.clone(), bf("agent"), agent));
                triples.push(Triple::new(
                    node,
                    bf("role"),
                    iri(RELATORS, &contributor.role),
                ));
                triples
            }
            Field::Subjects => {
                let Some(subject) = record.subjects.get(position) else {
                    return Ok(Vec::new());
                };
                let name = if subject.kind == "genre" {
                    "genreForm"
                } else {
                    "subject"
                };
                let node = self.subject(subject).await?;
                vec![Triple::new(of.clone(), bf(name), node)]
            }
            Field::Classifications => {
                let Some(value) = record.classifications.get(position) else {
                    return Ok(Vec::new());
                };
                let class = of_class(&value.scheme);
                let mut triples = vec![
                    link("classification"),
                    is_a(class.unwrap_or("Classification")),
                    with("classificationPortion", &value.class),
                ];
                if !value.item.is_empty() {
                    triples.push(with("itemPortion", &value.item));
                }
                if class.is_none() {
                    triples.extend(source(&node, &value.scheme));
                }
                triples
            }
            Field::Relations => {
                let Some(relation) = record.relations.get(position) else {
                    return Ok(Vec::new());
                };
                if let Some(work) = &relation.work {
                    let other = graph::find(self.conn, work).await?;
                    if other.is_none_or(|other| {
                        other.kind != Kind::Work || NamedOrBlankNode::from(other.node()) == *of
                    }) {
                        return Err(AppError::field(
                            "relations",
                            format!("There is no other work with the ID {work}."),
                        ));
                    }
                    vec![Triple::new(
                        of.clone(),
                        bf(&relation.relationship),
                        self.node(work),
                    )]
                } else {
                    vec![
                        link(&relation.relationship),
                        is_a("Work"),
                        labelled(&relation.title),
                    ]
                }
            }
            Field::Provisions => {
                let Some(value) = record.provisions.get(position) else {
                    return Ok(Vec::new());
                };
                let class =
                    self::of(&PROVISION_CLASSES, &value.kind).unwrap_or("ProvisionActivity");
                let mut triples = vec![link("provisionActivity"), is_a(class)];
                triples.extend(provision(
                    &node.into(),
                    &value.place,
                    &value.agent,
                    &value.date,
                ));
                triples
            }
            Field::Series => {
                let Some(value) = record.series.get(position) else {
                    return Ok(Vec::new());
                };
                let series = self.series(&value.title).await?;
                let mut triples = vec![
                    link("relation"),
                    is_a("Relation"),
                    Triple::new(
                        node.clone(),
                        bf("relationship"),
                        NamedNode::new_unchecked(SERIES),
                    ),
                    Triple::new(node.clone(), bf("associatedResource"), series),
                ];
                if !value.number.is_empty() {
                    triples.push(with("seriesEnumeration", &value.number));
                }
                triples
            }
            Field::Identifiers => {
                let Some(value) = record.identifiers.get(position) else {
                    return Ok(Vec::new());
                };
                identifier(of, value)
            }
            _ => Vec::new(),
        })
    }

    /// Finds or adds something that many works can refer to.
    async fn entity(
        &mut self,
        kind: Kind,
        class: &NamedNode,
        name: &str,
        uri: &str,
    ) -> Result<NamedNode, AppError> {
        let uri = normalize_authority(uri);
        let known = (kind, class.as_str().to_owned(), format!("{name}\n{uri}"));
        if let Some(node) = self.new.get(&known) {
            return Ok(node.clone());
        }
        let provider = provider_of(&uri);
        // Whoever has the same authority record, or else the same name, unless another authority
        // record from the same catalogue says that it is someone else.
        let found: Option<String> = sql(
            "WITH known AS (
                SELECT entity_id AS id, 0 AS rank FROM identity_links
                WHERE $4 <> '' AND provider = $5 AND kind = $1 AND external_id = $4 AND status = 'confirmed'
                UNION ALL
                SELECT entities.id, 1 FROM literal
                    JOIN entities ON entities.resource_id = literal.resource_id
                    JOIN resource_class AS class ON class.resource_id = entities.resource_id
                WHERE literal_hash(literal.value) = literal_hash($3) AND literal.value = $3
                    AND property = 'rdfs:label' AND entities.kind = $1
                    AND class.class::text = $2 AND NOT EXISTS (
                        SELECT FROM identity_links AS other WHERE other.entity_id = entities.id
                            AND other.status = 'confirmed' AND $4 <> '' AND other.provider = $5)
            )
            SELECT entities.id FROM known JOIN entities USING (id)
            WHERE state IN ('draft', 'published') ORDER BY rank, entities.created_at, entities.id LIMIT 1",
        )
        .bind(kind.key())
        .bind(class.as_str().trim_start_matches(BF))
        .bind(name)
        .bind(&uri)
        .bind(provider)
        .value(self.conn)
        .await?;
        let id = if let Some(id) = found {
            id
        } else {
            let id = self.change.entity(kind, State::Published, None);
            let node = self.node(&id);
            self.change.state(
                &id,
                [
                    Triple::new(node.clone(), rdf_type(), class.clone()),
                    Triple::new(node, label(), text(name, "")),
                ],
            );
            id
        };
        let node = self.node(&id);
        if !uri.is_empty() {
            self.identify(&id, &node, kind.key(), &uri).await?;
        }
        self.new.insert(known, node.clone());
        Ok(node)
    }

    async fn identify(
        &mut self,
        id: &str,
        node: &NamedNode,
        kind: &'static str,
        uri: &str,
    ) -> Result<(), AppError> {
        let known: Option<String> =
            sql("SELECT entity_id FROM identity_links WHERE entity_id = $1 AND external_id = $2")
                .bind(id)
                .bind(uri)
                .value(self.conn)
                .await?;
        if known.is_some() {
            return Ok(());
        }
        let authority = NamedNode::new(uri)
            .map_err(|_error| AppError::Validation(format!("“{uri}” is not a valid address.")))?;
        self.change.state(
            id,
            [Triple::new(
                node.clone(),
                iri(MADS, "isIdentifiedByAuthority"),
                authority,
            )],
        );
        self.change.identities.push(Identity {
            entity: id.to_owned(),
            provider: provider_of(uri).to_owned(),
            kind,
            external_id: uri.to_owned(),
            source_record: None,
        });
        Ok(())
    }

    pub async fn agent(&mut self, contributor: &Contributor) -> Result<NamedNode, AppError> {
        let class = class_of(&contributor.kind);
        self.entity(
            Kind::Agent,
            &class,
            &contributor.heading(),
            &contributor.uri,
        )
        .await
    }

    async fn subject(&mut self, subject: &Subject) -> Result<NamedNode, AppError> {
        // People and organizations are the same whether they write books or are written about.
        let is_agent = CLASSES
            .iter()
            .take(5)
            .any(|(kind, _)| *kind == subject.kind);
        let kind = if is_agent { Kind::Agent } else { Kind::Subject };
        let before = self.change.create.len();
        let node = self
            .entity(kind, &class_of(&subject.kind), &subject.term, &subject.uri)
            .await?;
        if self.change.create.len() > before
            && subject.scheme != "local"
            && let Some(id) = local_id(self.origin, node.as_str()).map(str::to_owned)
        {
            let namespace = if subject.kind == "genre" {
                GENRE_SCHEME
            } else {
                SUBJECT_SCHEME
            };
            if let Ok(scheme) = NamedNode::new(format!("{namespace}{}", subject.scheme)) {
                self.change
                    .state(&id, [Triple::new(node.clone(), bf("source"), scheme)]);
            }
        }
        Ok(node)
    }

    async fn series(&mut self, title: &str) -> Result<NamedNode, AppError> {
        let before = self.change.create.len();
        let node = self.entity(Kind::Series, &bf("Series"), title, "").await?;
        self.entitle(before, &node, title);
        Ok(node)
    }

    /// Gives something that was just added a title as well as a label.
    fn entitle(&mut self, before: usize, node: &NamedNode, title: &str) {
        if self.change.create.len() > before
            && let Some(id) = local_id(self.origin, node.as_str()).map(str::to_owned)
        {
            let blank = BlankNode::default();
            self.change.state(
                &id,
                [
                    Triple::new(node.clone(), bf("title"), blank.clone()),
                    Triple::new(blank.clone(), rdf_type(), bf("Title")),
                    Triple::new(blank, bf("mainTitle"), text(title, "")),
                ],
            );
        }
    }

    /// Hubs with the same title are the same if the main contributor is too.
    async fn hub(&mut self, title: &str, agent: Option<NamedNode>) -> Result<NamedNode, AppError> {
        let found: Option<String> = sql(
            "SELECT entities.id FROM literal JOIN entities ON entities.resource_id = literal.resource_id
            WHERE literal_hash(literal.value) = literal_hash($1) AND literal.value = $1
                AND property = 'rdfs:label' AND kind = 'hub' AND state IN ('draft', 'published')
                AND (SELECT min(agent.iri) FROM contribution_detail
                    JOIN resource AS agent ON agent.id = agent_id
                    WHERE contribution_detail.resource_id = entities.resource_id) IS NOT DISTINCT FROM $2
            ORDER BY entities.id LIMIT 1",
        )
        .bind(title)
        .bind(agent.as_ref().map(|agent| agent.as_str().to_owned()))
        .value(self.conn)
        .await?;
        if let Some(id) = found {
            return Ok(self.node(&id));
        }
        let before = self.change.create.len();
        let id = self.change.entity(Kind::Hub, State::Published, None);
        let node = self.node(&id);
        self.change.state(
            &id,
            [
                Triple::new(node.clone(), rdf_type(), bf("Hub")),
                Triple::new(node.clone(), label(), text(title, "")),
            ],
        );
        self.entitle(before, &node, title);
        if let Some(agent) = agent {
            let blank = BlankNode::default();
            self.change.state(
                &id,
                [
                    Triple::new(node.clone(), bf("contribution"), blank.clone()),
                    Triple::new(blank.clone(), rdf_type(), bf("PrimaryContribution")),
                    Triple::new(blank, bf("agent"), agent),
                ],
            );
        }
        Ok(node)
    }

    /// Takes over a description from another catalogue, whose addresses are replaced by the
    /// library's own. Agents and subjects become entities here.
    #[expect(
        clippy::too_many_lines,
        reason = "one step after another, in one transaction"
    )]
    pub async fn adopt(
        &mut self,
        foreign: &Description,
        work: &str,
        instance: &str,
    ) -> Result<Description, AppError> {
        // These repeat what is stated elsewhere, or are only true of the other catalogue.
        let skipped = [
            bf("hasInstance"),
            bf("instanceOf"),
            bf("relation"),
            iri("http://purl.org/dc/terms/", "isPartOf"),
            iri(BFLC, "aap"),
            iri(BFLC, "aap-normalized"),
            label(),
        ];
        let (subject, genre, agents) = (bf("subject"), bf("genreForm"), bf("agent"));
        let mut statements = Vec::new();
        let mut next = 0;
        for (from, id) in [
            (Some(&foreign.work), work),
            (foreign.instance.as_ref(), instance),
        ] {
            let Some(from) = from else { continue };
            let from = NamedOrBlankNode::from(from.clone());
            let to = NamedOrBlankNode::from(self.node(id));
            let mut queue = vec![from.clone()];
            let mut seen = HashSet::new();
            while let Some(node) = queue.pop() {
                if !seen.insert(node.clone()) {
                    continue;
                }
                for stored in foreign.about(&node) {
                    let mut triple = stored.triple();
                    if node == from {
                        if skipped.contains(&triple.predicate) {
                            continue;
                        }
                        triple.subject = to.clone();
                    }
                    let object = resource(&triple.object);
                    if let Some(object) = &object {
                        let is_subject =
                            node == from && [&subject, &genre].contains(&&triple.predicate);
                        let is_agent =
                            triple.predicate == agents && foreign.has_class(&node, "Contribution");
                        let name = foreign.name(object);
                        if !name.is_empty() && is_agent {
                            triple.object = self.agent(&foreign.contributor(object)).await?.into();
                        } else if !name.is_empty() && is_subject {
                            let classes = foreign.classes(object);
                            let kind = CLASSES
                                .iter()
                                .find(|(_, class)| classes.iter().any(|known| known == class))
                                .map_or("topic", |(kind, _)| kind);
                            let uri = foreign.authority(object);
                            let value = Subject {
                                kind: if triple.predicate == genre {
                                    "genre"
                                } else {
                                    kind
                                }
                                .to_owned(),
                                scheme: foreign.scheme(object, &uri),
                                term: name,
                                uri,
                            };
                            triple.object = self.subject(&value).await?.into();
                        } else if matches!(object, NamedOrBlankNode::BlankNode(_)) {
                            queue.push(object.clone());
                        }
                    }
                    next -= 1;
                    statements.push(Stored {
                        id: next,
                        owner: Some(id.to_owned()),
                        quad: triple.in_graph(oxrdf::GraphName::DefaultGraph),
                    });
                }
            }
        }
        // What the new entities are called, for reading the result.
        let mut all = statements;
        for addition in &self.change.add {
            next -= 1;
            all.push(Stored {
                id: next,
                owner: None,
                quad: addition
                    .triple
                    .clone()
                    .in_graph(oxrdf::GraphName::DefaultGraph),
            });
        }
        let linked: Vec<String> = all
            .iter()
            .filter_map(|stored| match &stored.quad.object {
                Term::NamedNode(node) => local_id(self.origin, node.as_str()).map(str::to_owned),
                _ => None,
            })
            .collect();
        for mut stored in graph::load(self.conn, &linked).await? {
            stored.owner = None;
            all.push(stored);
        }
        Ok(Description::new(
            self.node(work),
            Some(self.node(instance)),
            all,
        ))
    }
}

fn of_class(scheme: &str) -> Option<&'static str> {
    of(&CLASSIFICATIONS, scheme)
}

fn is(term: &Term, prefix: &str, name: &str) -> bool {
    matches!(term, Term::NamedNode(node) if node.as_str().strip_prefix(prefix) == Some(name))
}

fn literal(of: &NamedOrBlankNode, name: &str, value: &str) -> Triple {
    Triple::new(of.clone(), bf(name), text(value, ""))
}

/// Names a vocabulary by its code.
fn source(of: &BlankNode, code: &str) -> [Triple; 3] {
    let node = BlankNode::default();
    [
        Triple::new(of.clone(), bf("source"), node.clone()),
        Triple::new(node.clone(), rdf_type(), bf("Source")),
        Triple::new(node, label(), text(code, "")),
    ]
}

pub fn identifier(of: &NamedOrBlankNode, value: &Identifier) -> Vec<Triple> {
    let node = BlankNode::default();
    let class = self::of(&IDENTIFIERS, &value.scheme);
    let mut triples = vec![
        Triple::new(of.clone(), bf("identifiedBy"), node.clone()),
        Triple::new(node.clone(), rdf_type(), bf(class.unwrap_or("Local"))),
        Triple::new(node.clone(), iri(rdf::RDF, "value"), text(&value.value, "")),
    ];
    if class.is_none() {
        triples.extend(source(&node, "Open Library"));
    }
    if !value.qualifier.is_empty() {
        triples.push(Triple::new(
            node.clone(),
            bf("qualifier"),
            text(&value.qualifier, ""),
        ));
    }
    if value.invalid {
        triples.push(Triple::new(
            node,
            bf("status"),
            NamedNode::new_unchecked(INVALID),
        ));
    }
    triples
}

fn provision(node: &NamedOrBlankNode, place: &str, agent: &str, date: &str) -> Vec<Triple> {
    let mut triples = Vec::new();
    for (property, class, value) in [("place", "Place", place), ("agent", "Agent", agent)] {
        if !value.is_empty() {
            let blank = BlankNode::default();
            triples.extend([
                Triple::new(node.clone(), bf(property), blank.clone()),
                Triple::new(blank.clone(), rdf_type(), bf(class)),
                Triple::new(blank, label(), text(value, "")),
            ]);
        }
    }
    if !date.is_empty() {
        triples.push(literal(node, "date", date));
    }
    triples
}

/// Changes only the words of a title that differ, so that whatever else is known about it stays.
fn title(
    description: &Description,
    of: &NamedOrBlankNode,
    words: &[String; 4],
    language: &str,
    language_changed: bool,
    removed: &mut HashSet<i64>,
) -> Vec<Triple> {
    let mut triples = Vec::new();
    let node = if let Some((_, node)) = description.title(of) {
        node
    } else {
        let node = NamedOrBlankNode::from(BlankNode::default());
        triples.push(Triple::new(
            of.clone(),
            bf("title"),
            Term::from(node.clone()),
        ));
        triples.push(Triple::new(node.clone(), rdf_type(), bf("Title")));
        node
    };
    for (name, value) in ["mainTitle", "subtitle", "partNumber", "partName"]
        .into_iter()
        .zip(words)
    {
        let old = match name {
            "mainTitle" => description.main_title(&node),
            _ => description.literal(&node, &bf(name)),
        };
        let same_words = old.map_or_default(lexical) == *value;
        if same_words && (!language_changed || value.is_empty()) {
            continue;
        }
        removed.extend(old.map(|old| old.id));
        if name == "mainTitle" {
            // A label of the whole title would be wrong now.
            let label = label();
            removed.extend(description.with(&node, &label).map(|stored| stored.id));
        }
        if !value.is_empty() {
            triples.push(Triple::new(node.clone(), bf(name), text(value, language)));
        }
    }
    triples
}

fn publication(
    description: &Description,
    of: &NamedOrBlankNode,
    old: &Record,
    new: &Record,
    removed: &mut HashSet<i64>,
) -> Vec<Triple> {
    let Some((_, node)) = description.publication(of) else {
        if new.place.is_empty() && new.publisher.is_empty() && new.published.is_empty() {
            return Vec::new();
        }
        let node = NamedOrBlankNode::from(BlankNode::default());
        let mut triples = vec![
            Triple::new(
                of.clone(),
                bf("provisionActivity"),
                Term::from(node.clone()),
            ),
            Triple::new(node.clone(), rdf_type(), bf("Publication")),
        ];
        triples.extend(provision(&node, &new.place, &new.publisher, &new.published));
        return triples;
    };
    let [place, agent, date] = description.provision(&node);
    let mut wanted = ["", "", ""];
    for ((old, new), ((_, ids), wanted)) in [
        (&old.place, &new.place),
        (&old.publisher, &new.publisher),
        (&old.published, &new.published),
    ]
    .into_iter()
    .zip([place, agent, date].into_iter().zip(&mut wanted))
    {
        if old != new {
            removed.extend(ids);
            *wanted = new.as_str();
        }
    }
    // The statement as a whole would be wrong now.
    let statement = bf("publicationStatement");
    removed.extend(description.with(of, &statement).map(|stored| stored.id));
    let [place, agent, date] = wanted;
    provision(&node, place, agent, date)
}

/// A new work with its first edition, from a form or from another catalogue.
pub struct NewWork<'a> {
    pub record: &'a Record,
    pub state: State,
    pub digital: bool,
    /// The original description, if it is in BIBFRAME
    pub original: Option<&'a Description>,
    /// Add an edition to this work instead.
    pub work: Option<&'a str>,
}

/// Returns the IDs of the work and the edition.
pub async fn create(
    conn: &mut AsyncPgConnection,
    origin: &Url,
    change: &mut ChangeSet,
    new: NewWork<'_>,
) -> Result<(String, String), AppError> {
    let work = match new.work {
        Some(work) => graph::get_active(conn, work, Kind::Work).await?.id,
        None => change.entity(Kind::Work, new.state, None),
    };
    let instance = change.entity(Kind::Instance, new.state, Some(&work));
    if let Some(created) = change.create.last_mut() {
        created.digital = new.digital;
    }
    let node = |id: &str| NamedNode::new_unchecked(entity_iri(origin, id));
    let existing = if let Some(work) = new.work {
        Some(Description::load(conn, origin, work, None).await?)
    } else {
        change.state(&work, [Triple::new(node(&work), rdf_type(), bf("Work"))]);
        None
    };
    change.state(
        &instance,
        [
            Triple::new(node(&instance), rdf_type(), bf("Instance")),
            Triple::new(node(&instance), bf("instanceOf"), node(&work)),
        ],
    );
    let mut editor = Editor::start(conn, origin, change).await?;
    let fields: Vec<Field> = if new.work.is_some() {
        Field::INSTANCE.to_vec()
    } else {
        Field::all().collect()
    };
    let mut record = new.record.clone();
    let description = match (new.original, existing) {
        (Some(original), None) => {
            let mut adopted = editor.adopt(original, &work, &instance).await?;
            // The types were stated above.
            adopted.statements.retain(|stored| {
                stored.owner.is_none()
                    || !(stored.quad.predicate == rdf_type()
                        && (stored.quad.object == bf("Work").into()
                            || stored.quad.object == bf("Instance").into()))
            });
            for stored in &mut adopted.statements {
                // Only for reading.
                if stored.owner.is_none() && stored.id < 0 {
                    stored.id += i64::MAX;
                }
            }
            Description::new(
                adopted.work.clone(),
                adopted.instance.clone(),
                adopted.statements,
            )
        }
        (_, existing) => {
            let mut statements = existing.map_or_default(|d| d.statements);
            if new.work.is_some() {
                let of = Description::new(node(&work), None, statements.clone());
                // Editions have the work's title unless they say otherwise.
                let work = of.record();
                record = record.as_edition_of(&work);
                for field in [
                    Field::Title,
                    Field::TitleLanguage,
                    Field::Subtitle,
                    Field::PartNumber,
                    Field::PartName,
                ] {
                    record.copy(field, &work);
                }
            }
            statements.retain(|stored| stored.id > 0);
            Description::new(node(&work), Some(node(&instance)), statements)
        }
    };
    editor.edit(&description, &record, &fields).await?;
    change.remove.retain(|id| *id < i64::MAX / 2);
    Ok((work, instance))
}

/// The valid numbers in a record, in the form that search uses, such as `isbn:9780141439518`.
pub fn identifier_key(class: &str, value: &str) -> Option<String> {
    let value = value.trim();
    let scheme = IDENTIFIERS
        .iter()
        .find(|(_, known)| *known == class)
        .map_or("local", |(scheme, _)| scheme);
    let value = match scheme {
        "isbn" => normalize_isbn(value)?,
        "lccn" => normalize_lccn(value)?,
        "oclc" => value
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .to_owned(),
        "doi" => value
            .trim_start_matches("https://doi.org/")
            .trim_start_matches("http://dx.doi.org/")
            .trim_start_matches("doi:")
            .to_lowercase(),
        "issn" => value.to_uppercase(),
        _ => value.to_owned(),
    };
    (!value.is_empty()).then(|| format!("{scheme}:{value}"))
}

/// Keeps what a source sent, and returns the ID of the copy.
pub async fn keep_source(
    conn: &mut AsyncPgConnection,
    provider: &str,
    kind: &str,
    external_id: &str,
    source_iri: &str,
    media_type: &str,
    body: &str,
) -> Result<Uuid, AppError> {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(body).to_vec();
    let id = sql("INSERT INTO source_records (provider, kind, external_id, source_iri, media_type, body, digest)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (provider, kind, external_id, digest) DO UPDATE SET retrieved_at = now()
        RETURNING id")
    .bind(provider)
    .bind(kind)
    .bind(external_id)
    .bind(source_iri)
    .bind(media_type)
    .bind(body)
    .bind(digest)
    .value(conn)
    .await?;
    Ok(id.ok_or_else(|| anyhow::anyhow!("the source record has no ID"))?)
}
