//! Just enough HTML to check what a program can check about pages.

use super::Page;

use std::collections::{BTreeMap, BTreeSet};

const EMPTY: [&str; 9] = [
    "meta", "link", "input", "img", "br", "hr", "path", "circle", "rect",
];

#[derive(Debug, Clone, Default)]
pub struct Tag {
    pub name: String,
    pub attributes: BTreeMap<String, String>,
    /// The text inside, with that of pictures and hidden labels
    pub text: String,
    /// The names of the elements around it
    pub inside: Vec<String>,
}

impl Tag {
    pub fn get(&self, name: &str) -> &str {
        self.attributes.get(name).map_or("", String::as_str)
    }

    pub fn has(&self, name: &str) -> bool {
        self.attributes.contains_key(name)
    }
}

fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    text.replace("&#34;", "\"")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#60;", "<")
        .replace("&lt;", "<")
        .replace("&#62;", ">")
        .replace("&gt;", ">")
        .replace("&#38;", "&")
        .replace("&amp;", "&")
}

/// Every element in its order. Fails if they aren't nested properly.
#[track_caller]
pub fn parse(page: &str) -> Vec<Tag> {
    let (mut tags, mut open): (Vec<Tag>, Vec<usize>) = (Vec::new(), Vec::new());
    let mut rest = page;
    while let Some(start) = rest.find('<') {
        let text = decode(rest[..start].trim());
        for index in &open {
            tags[*index].text += &text;
        }
        rest = &rest[start..];
        if rest.starts_with("<!--") {
            rest = &rest[rest.find("-->").expect("an open comment") + 3..];
            continue;
        }
        // Attributes are quoted, and can contain the end of a tag.
        let mut quoted = false;
        let end = rest.find(|c| {
            quoted ^= c == '"';
            c == '>' && !quoted
        });
        let end = end.expect("an open tag");
        let (tag, after) = (&rest[1..end], &rest[end + 1..]);
        rest = after;
        if tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            let last = open
                .pop()
                .unwrap_or_else(|| panic!("nothing to close with {name}"));
            assert_eq!(
                tags[last].name,
                name.trim(),
                "wrong nesting near {}",
                after.chars().take(200).collect::<String>()
            );
            continue;
        }
        let name: String = tag
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '/')
            .collect();
        let (mut attributes, mut left) = (
            BTreeMap::new(),
            tag[name.len()..].trim_start().trim_end_matches('/'),
        );
        while !left.is_empty() {
            let end = left
                .find(|c: char| c == '=' || c.is_whitespace())
                .unwrap_or(left.len());
            let key = left[..end].to_owned();
            left = &left[end..];
            let mut value = String::new();
            if let Some(quoted) = left.strip_prefix("=\"") {
                let end = quoted.find('"').expect("an open attribute");
                value = decode(&quoted[..end]);
                left = &quoted[end + 1..];
            } else {
                assert!(!left.starts_with('='), "{key} isn't quoted in {tag}");
            }
            assert!(
                attributes.insert(key.clone(), value).is_none(),
                "{key} is there twice in {tag}"
            );
            left = left.trim_start();
        }
        let inside = open
            .iter()
            .map(|index: &usize| tags[*index].name.clone())
            .collect();
        tags.push(Tag {
            text: attributes.get("alt").cloned().unwrap_or_default(),
            name: name.clone(),
            attributes,
            inside,
        });
        if matches!(name.as_str(), "script" | "style") {
            rest = &rest[rest.find("</").unwrap()..];
        }
        if !EMPTY.contains(&name.as_str()) && !tag.ends_with('/') {
            open.push(tags.len() - 1);
        }
    }
    assert!(
        open.is_empty(),
        "{:?} is open at the end",
        open.iter()
            .map(|index| &tags[*index].name)
            .collect::<Vec<_>>()
    );
    tags
}

/// What a program can tell about whether everyone can use a page.
pub fn problems(tags: &[Tag]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut ids = BTreeSet::new();
    for tag in tags {
        if tag.has("id") && !ids.insert(tag.get("id")) {
            problems.push(format!("the id {:?} is there twice", tag.get("id")));
        }
    }
    let labels: BTreeSet<&str> = tags
        .iter()
        .filter(|tag| tag.name == "label")
        .map(|tag| tag.get("for"))
        .collect();
    let mut level = 0;
    for tag in tags {
        let shown = format!("<{} {:?}>", tag.name, tag.attributes);
        for name in ["for", "aria-labelledby", "aria-controls", "list"] {
            for id in tag
                .get(name)
                .split_whitespace()
                .filter(|id| !ids.contains(id))
            {
                problems.push(format!(
                    "{name} of {shown} leads to {id}, which isn't there"
                ));
            }
        }
        if let Some(id) = tag.get("href").strip_prefix('#')
            && !ids.contains(id)
        {
            problems.push(format!("{shown} leads nowhere"));
        }
        let named = !tag.text.trim().is_empty()
            || !tag.get("aria-label").is_empty()
            || tag.has("aria-labelledby");
        match tag.name.as_str() {
            "input" | "select" | "textarea" if tag.get("type") != "hidden" => {
                let labelled = labels.contains(tag.get("id")) && tag.has("id")
                    || tag.inside.iter().any(|name| name == "label")
                    || tag.has("aria-label");
                if !labelled {
                    problems.push(format!("{shown} has no label"));
                }
            }
            "a" | "button" | "label" | "legend" | "h1" | "h2" | "h3" | "h4" | "caption"
            | "summary"
                if !named =>
            {
                problems.push(format!("{shown} is empty"));
            }
            "img" if !tag.has("alt") => problems.push(format!("{shown} has no alt")),
            "th" if !tag.has("scope") => problems.push(format!("{shown} has no scope")),
            _ => {}
        }
        if let Some(next) = tag
            .name
            .strip_prefix('h')
            .and_then(|level| level.parse::<u8>().ok())
        {
            if next > level + 1 {
                problems.push(format!("the heading {:?} skips a level", tag.text));
            }
            level = next;
        }
        if tag.has("style") || tag.attributes.keys().any(|name| name.starts_with("on")) {
            problems.push(format!("{shown} has code or style that the policy forbids"));
        }
    }
    let count = |name: &str| tags.iter().filter(|tag| tag.name == name).count();
    if count("h1") != 1 || count("main") != 1 || count("title") != 1 {
        problems.push("there isn't one heading, title and main part".to_owned());
    }
    problems
}

#[track_caller]
pub fn fill(
    page: &Page,
    action: &str,
    button: &str,
    changes: &[(&str, &str)],
) -> (String, Vec<(String, String)>) {
    let start = page
        .body
        .match_indices("<form")
        .map(|(at, _)| &page.body[at..])
        .find(|form| {
            let end = form
                .find("</form>")
                .unwrap_or_else(|| panic!("an open form in {form}"));
            form[..form.find('>').unwrap()].contains(&format!("action=\"{action}\""))
                && form[..end].contains(button)
        });
    let form = start.unwrap_or_else(|| panic!("no form {action} with {button} in {}", page.body));
    let tags = parse(&form[..form.find("</form>").unwrap() + 7]);
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut select = String::new();
    for tag in &tags {
        let name = tag.get("name").to_owned();
        match tag.name.as_str() {
            "input" if matches!(tag.get("type"), "checkbox" | "radio") && !tag.has("checked") => {}
            "input" if name != "csrf" => fields.push((name, tag.get("value").to_owned())),
            "textarea" => fields.push((name, tag.text.clone())),
            "button" if tag.text.contains(button) && !name.is_empty() => {
                fields.push((name, tag.get("value").to_owned()));
            }
            "select" => {
                select = name;
                fields.push((select.clone(), String::new()));
            }
            "option" if tag.inside.iter().any(|name| name == "select") => {
                let field = fields
                    .iter_mut()
                    .rev()
                    .find(|(name, _)| *name == select)
                    .unwrap();
                if tag.has("selected") || field.1.is_empty() {
                    field.1 = tag.get("value").to_owned();
                }
            }
            _ => {}
        }
    }
    for (name, value) in changes {
        let known: Vec<usize> = fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field.0 == *name)
            .map(|(index, _)| index)
            .collect();
        match known.as_slice() {
            [index] => fields[*index].1 = (*value).to_owned(),
            _ => fields.push(((*name).to_owned(), (*value).to_owned())),
        }
    }
    (tags[0].get("action").to_owned(), fields)
}
