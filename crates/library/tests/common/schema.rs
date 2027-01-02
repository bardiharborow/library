//! Checks values against JSON Schema, as far as the schemas in `tests/data` use it.

use std::collections::BTreeMap;

use serde_json::Value;

/// Schemas by their addresses
pub struct Schemas(BTreeMap<String, Value>);

impl Schemas {
    /// Those of OPDS 2.0 and the Readium manifests, as of January 2027
    pub fn opds() -> Self {
        let files =
            std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/opds")).unwrap();
        let schemas = files.map(|file| {
            let schema: Value =
                serde_json::from_slice(&std::fs::read(file.unwrap().path()).unwrap()).unwrap();
            (schema["$id"].as_str().unwrap().to_owned(), schema)
        });
        Self(schemas.collect())
    }

    /// One document that refers to itself
    pub fn document(document: Value) -> Self {
        Self(BTreeMap::from([("doc:///".to_owned(), document)]))
    }

    /// What is wrong with a value. `address` can point into a schema.
    pub fn check(&self, address: &str, value: &Value) -> Vec<String> {
        let mut problems = Vec::new();
        self.follow("doc:///", address, value, "", &mut problems);
        problems
    }

    fn follow(
        &self,
        base: &str,
        reference: &str,
        value: &Value,
        path: &str,
        problems: &mut Vec<String>,
    ) {
        let base: url::Url = base.parse().unwrap();
        let mut address = base.join(reference).unwrap();
        let fragment = address.fragment().unwrap_or("").to_owned();
        address.set_fragment(None);
        let document = self
            .0
            .get(address.as_str())
            .unwrap_or_else(|| panic!("no schema {address}"));
        let schema = document
            .pointer(&fragment)
            .unwrap_or_else(|| panic!("nothing at {fragment} in {address}"));
        self.test(address.as_str(), schema, value, path, problems);
    }

    fn fits(&self, base: &str, schema: &Value, value: &Value) -> bool {
        let mut problems = Vec::new();
        self.test(base, schema, value, "", &mut problems);
        problems.is_empty()
    }

    fn test(
        &self,
        base: &str,
        schema: &Value,
        value: &Value,
        path: &str,
        problems: &mut Vec<String>,
    ) {
        let Some(rules) = schema.as_object() else {
            if schema == &Value::Bool(false) {
                problems.push(format!("{path} isn't allowed"));
            }
            return;
        };
        for (rule, wanted) in rules {
            let list = || wanted.as_array().unwrap();
            let fine = match rule.as_str() {
                "$ref" => {
                    self.follow(base, wanted.as_str().unwrap(), value, path, problems);
                    true
                }
                "type" => {
                    let is = |name: &Value| match name.as_str().unwrap() {
                        "object" => value.is_object(),
                        "array" => value.is_array(),
                        "string" => value.is_string(),
                        "boolean" => value.is_boolean(),
                        "integer" => value.is_i64() || value.is_u64(),
                        "number" => value.is_number(),
                        "null" => value.is_null(),
                        other => panic!("unknown type {other}"),
                    };
                    wanted
                        .as_array()
                        .map_or_else(|| is(wanted), |names| names.iter().any(is))
                }
                "enum" => list().contains(value),
                "const" => wanted == value,
                "anyOf" => list().iter().any(|schema| self.fits(base, schema, value)),
                "oneOf" => {
                    list()
                        .iter()
                        .filter(|schema| self.fits(base, schema, value))
                        .count()
                        == 1
                }
                "allOf" => {
                    for schema in list() {
                        self.test(base, schema, value, path, problems);
                    }
                    true
                }
                "not" => !self.fits(base, wanted, value),
                "required" if value.is_object() => list()
                    .iter()
                    .all(|name| value.get(name.as_str().unwrap()).is_some()),
                "properties" => {
                    for (name, schema) in wanted.as_object().unwrap() {
                        if let Some(value) = value.get(name) {
                            self.test(base, schema, value, &format!("{path}/{name}"), problems);
                        }
                    }
                    true
                }
                "additionalProperties" if value.is_object() => {
                    let known = rules.get("properties").and_then(Value::as_object);
                    for (name, value) in value.as_object().unwrap() {
                        if known.is_none_or(|known| !known.contains_key(name))
                            && !rules.contains_key("patternProperties")
                        {
                            self.test(base, wanted, value, &format!("{path}/{name}"), problems);
                        }
                    }
                    true
                }
                "items" if value.is_array() => {
                    for (index, value) in value.as_array().unwrap().iter().enumerate() {
                        self.test(base, wanted, value, &format!("{path}/{index}"), problems);
                    }
                    true
                }
                "contains" if value.is_array() => value
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|value| self.fits(base, wanted, value)),
                "minItems" if value.is_array() => {
                    value.as_array().unwrap().len() as u64 >= wanted.as_u64().unwrap()
                }
                "uniqueItems" if value.is_array() => {
                    let values = value.as_array().unwrap();
                    values
                        .iter()
                        .enumerate()
                        .all(|(index, value)| !values[..index].contains(value))
                }
                "minLength" if value.is_string() => {
                    value.as_str().unwrap().chars().count() as u64 >= wanted.as_u64().unwrap()
                }
                "minimum" if value.is_number() => value.as_f64() >= wanted.as_f64(),
                "exclusiveMinimum" if value.is_number() => value.as_f64() > wanted.as_f64(),
                "maximum" if value.is_number() => value.as_f64() <= wanted.as_f64(),
                "format" if value.is_string() => {
                    let text = value.as_str().unwrap();
                    match wanted.as_str().unwrap() {
                        "uri" => url::Url::parse(text).is_ok(),
                        "date" => text.len() == 10,
                        "date-time" => time::OffsetDateTime::parse(
                            text,
                            &time::format_description::well_known::Rfc3339,
                        )
                        .is_ok(),
                        _ => true,
                    }
                }
                _ => true,
            };
            if !fine {
                let shown: String = value.to_string().chars().take(200).collect();
                problems.push(format!(
                    "{path}: {shown} breaks {rule} {}",
                    wanted.to_string().chars().take(200).collect::<String>()
                ));
            }
        }
    }
}
