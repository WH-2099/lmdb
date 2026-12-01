use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(hex, "{byte:02x}").expect("writing to a String");
    }
    hex
}

pub(crate) fn is_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    pub sources: BTreeMap<String, Source>,
    pub targets: Vec<Target>,
    pub profiles: BTreeMap<String, Profile>,
    pub fields: BTreeMap<String, Field>,
    pub terms: BTreeMap<String, BTreeMap<String, Term>>,
    #[serde(default)]
    pub subjects: BTreeMap<String, Subject>,
    #[serde(default)]
    pub documents: BTreeMap<String, Vec<DocumentRule>>,
    #[serde(default)]
    pub reviews: Vec<Review>,
    #[serde(default)]
    pub checks: Vec<Check>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub publisher: String,
    pub host: String,
    pub entry: String,
    pub scope: String,
    pub access: String,
    pub retention: String,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub source: String,
    pub url: String,
    pub profile: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub revision: Option<String>,
    pub subject: Option<String>,
    pub heading: Option<String>,
    #[serde(default)]
    pub guards: BTreeMap<String, Value>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub layout: Layout,
    #[serde(default)]
    pub root: String,
    pub id_path: Option<String>,
    pub label_path: Option<String>,
    pub namespace: Option<String>,
    pub subject_kind: Option<String>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub links: Vec<LinkRule>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkRule {
    pub path: String,
    pub relation: String,
    pub namespace: String,
    pub kind: String,
    #[serde(default)]
    pub object_values: bool,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    One,
    List,
    Map,
    Html,
    Markdown,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub kind: Kind,
    pub definition: String,
    pub scope: String,
    pub basis: String,
    pub scheme: Option<String>,
    pub unit: Option<String>,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Text,
    Integer,
    Number,
    Boolean,
    Term,
    Set,
    Sequence,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Term => "term",
            Self::Set => "set",
            Self::Sequence => "sequence",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub path: String,
    pub field: String,
    #[serde(default)]
    pub aliases: BTreeMap<String, String>,
    #[serde(default)]
    pub quantity: bool,
    pub exhaustive: Option<bool>,
    pub exhaustive_path: Option<String>,
    pub default: Option<Value>,
    pub default_basis: Option<String>,
    pub protected_parent_keys: Option<Vec<String>>,
    pub condition: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subject {
    pub kind: String,
    pub label: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Term {
    Definition(String),
    Named { label: String, definition: String },
}

impl Term {
    pub fn describe<'a>(&'a self, code: &'a str) -> (&'a str, &'a str) {
        match self {
            Self::Definition(definition) => (code, definition),
            Self::Named { label, definition } => (label, definition),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub subject: String,
    pub role: String,
    pub status: String,
    pub anchor: String,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "form", rename_all = "snake_case", deny_unknown_fields)]
pub enum DocumentRule {
    Table {
        row_header: String,
        column: String,
        rows: BTreeMap<String, String>,
        field: String,
        condition: Option<String>,
        currency_prefix: Option<String>,
    },
    Passage {
        anchors: Vec<String>,
        text_sha256: Option<String>,
        pattern: String,
        scale: Option<i64>,
        field: String,
        condition: Option<String>,
        bindings: Vec<Decision>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub target: String,
    pub sha256: String,
    pub locator: String,
    pub field: String,
    pub decisions: Vec<Decision>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub target: String,
    pub field: String,
    pub subject: String,
    pub value: Value,
    #[serde(default)]
    pub forbidden: bool,
}

fn valid_key(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}
fn pointer(s: &str) -> bool {
    (s.is_empty() || s.starts_with('/'))
        && s.split('~')
            .skip(1)
            .all(|part| part.starts_with('0') || part.starts_with('1'))
}

impl Registry {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let reg: Self = serde_json::from_slice(bytes).context("invalid registry JSON")?;
        let mut ids = BTreeSet::new();
        ensure!(!reg.targets.is_empty(), "registry has no targets");
        for (id, src) in &reg.sources {
            ensure!(
                valid_key(id)
                    && !src.publisher.is_empty()
                    && src.retention == "local_original_factual_export",
                "invalid source or retention policy: {id}"
            );
        }
        for target in &reg.targets {
            ensure!(
                valid_key(&target.id) && ids.insert(&target.id),
                "invalid or duplicate target {}",
                target.id
            );
            ensure!(
                reg.sources.contains_key(&target.source)
                    && reg.profiles.contains_key(&target.profile),
                "unknown source/profile for {}",
                target.id
            );
            ensure!(
                !target.required || target.enabled,
                "required target {} is disabled",
                target.id
            );
            let url = reqwest::Url::parse(&target.url)?;
            ensure!(
                matches!(url.scheme(), "https" | "http")
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none(),
                "invalid source URL"
            );
            if let Some(id) = &target.subject {
                ensure!(reg.subjects.contains_key(id), "unregistered subject {id}");
            }
            ensure!(
                target.guards.keys().all(|p| pointer(p)),
                "invalid guard path"
            );
            let profile = &reg.profiles[&target.profile];
            ensure!(
                target.subject.is_none() || !matches!(profile.layout, Layout::List | Layout::Map),
                "multi-record target {} needs per-record identities",
                target.id
            );
            ensure!(
                target.heading.is_none() || profile.layout == Layout::Markdown,
                "heading guard only applies to Markdown"
            );
            if target.subject.is_some()
                && let Some(id) = &profile.id_path
            {
                ensure!(
                    target.guards.contains_key(&format!("{}{id}", profile.root)),
                    "fixed subject with native ID requires an identity guard"
                );
            }
            if matches!(profile.layout, Layout::One) {
                ensure!(
                    target.subject.is_some() || profile.id_path.is_some(),
                    "single object needs an identity: {}",
                    target.id
                );
            }
            if matches!(profile.layout, Layout::Html | Layout::Markdown) {
                ensure!(
                    reg.documents
                        .get(&target.id)
                        .is_some_and(|rules| !rules.is_empty()),
                    "document needs reviewed anchors: {}",
                    target.id
                );
            }
        }
        for (scheme, terms) in &reg.terms {
            for (code, term) in terms {
                let (label, definition) = term.describe(code);
                ensure!(
                    [scheme.as_str(), code, label, definition]
                        .iter()
                        .all(|s| !s.trim().is_empty()),
                    "empty vocabulary code, label or definition in {scheme}"
                );
            }
        }
        for (code, field) in &reg.fields {
            ensure!(
                valid_key(code) && !field.definition.is_empty() && !field.basis.is_empty(),
                "invalid field {code}"
            );
            let categorical = matches!(field.kind, Kind::Term | Kind::Set | Kind::Sequence);
            ensure!(
                categorical == field.scheme.is_some()
                    && field.scheme.iter().all(|s| reg.terms.contains_key(s)),
                "invalid scheme for {code}"
            );
        }
        for (id, profile) in &reg.profiles {
            ensure!(
                pointer(&profile.root)
                    && profile
                        .id_path
                        .iter()
                        .chain(&profile.label_path)
                        .all(|p| pointer(p)),
                "invalid record pointer in {id}"
            );
            for link in &profile.links {
                ensure!(
                    pointer(&link.path)
                        && !link.namespace.contains('/')
                        && !link.namespace.is_empty(),
                    "invalid reference rule in {id}"
                );
            }
            if profile.id_path.is_some() || matches!(profile.layout, Layout::Map | Layout::List) {
                ensure!(
                    profile
                        .namespace
                        .as_ref()
                        .is_some_and(|s| !s.is_empty() && !s.contains('/'))
                        && profile.subject_kind.is_some(),
                    "missing identity namespace in {id}"
                );
            }
            let mut seen = BTreeSet::new();
            for rule in &profile.rules {
                ensure!(
                    rule.default.is_some()
                        == rule.default_basis.as_ref().is_some_and(|s| !s.is_empty()),
                    "a source default needs its documented basis in {id}"
                );
                let field = reg
                    .fields
                    .get(&rule.field)
                    .context("rule references unknown field")?;
                if rule.default.is_some() {
                    ensure!(
                        crate::extract::valid_default(rule, field),
                        "invalid default for {id}/{}",
                        rule.field
                    );
                }
                ensure!(
                    rule.path.starts_with('/')
                        && pointer(&rule.path)
                        && seen.insert((&rule.path, &rule.field)),
                    "invalid or duplicate rule in {id}"
                );
                ensure!(
                    rule.exhaustive_path.iter().all(|p| pointer(p))
                        && !(rule.exhaustive.is_some() && rule.exhaustive_path.is_some()),
                    "ambiguous set coverage in {id}"
                );
                ensure!(
                    !rule.quantity
                        || (field.unit.is_some()
                            && matches!(field.kind, Kind::Integer | Kind::Number)),
                    "invalid quantity rule in {id}"
                );
                for term in rule.aliases.values() {
                    ensure!(
                        field
                            .scheme
                            .as_ref()
                            .is_some_and(|s| reg.terms[s].contains_key(term)),
                        "unknown approved term {term} in {id}"
                    );
                }
            }
        }
        for (id, rules) in &reg.documents {
            ensure!(ids.contains(id), "unknown document target {id}");
            for rule in rules {
                let field = match rule {
                    DocumentRule::Table { rows, field, .. } => {
                        ensure!(
                            !rows.is_empty() && rows.values().all(|s| reg.subjects.contains_key(s)),
                            "unknown table subject in {id}"
                        );
                        field
                    }
                    DocumentRule::Passage {
                        anchors,
                        pattern,
                        bindings,
                        field,
                        scale,
                        ..
                    } => {
                        let re = regex::Regex::new(pattern)?;
                        ensure!(
                            !anchors.is_empty()
                                && re.captures_len() == 2
                                && scale.is_none_or(|s| s > 0),
                            "invalid passage rule in {id}"
                        );
                        for b in bindings {
                            ensure!(
                                reg.subjects.contains_key(&b.subject)
                                    && matches!(
                                        b.status.as_str(),
                                        "confirmed" | "candidate" | "rejected"
                                    )
                                    && matches!(b.role.as_str(), "subject" | "mention")
                                    && !b.anchor.is_empty()
                                    && !b.reason.is_empty(),
                                "invalid binding in {id}"
                            );
                        }
                        field
                    }
                };
                ensure!(
                    reg.fields.contains_key(field),
                    "unknown document field {field}"
                );
            }
        }
        for review in &reg.reviews {
            ensure!(
                ids.contains(&review.target)
                    && reg.fields.contains_key(&review.field)
                    && review.sha256.len() == 64
                    && review
                        .sha256
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
                "invalid review scope"
            );
            ensure!(!review.decisions.is_empty(), "empty review");
            for d in &review.decisions {
                ensure!(
                    reg.subjects.contains_key(&d.subject)
                        && matches!(d.role.as_str(), "subject" | "mention")
                        && matches!(d.status.as_str(), "confirmed" | "rejected" | "candidate")
                        && !d.anchor.is_empty()
                        && !d.reason.is_empty(),
                    "invalid reviewed binding"
                );
            }
        }
        for check in &reg.checks {
            ensure!(
                ids.contains(&check.target) && reg.fields.contains_key(&check.field),
                "invalid acceptance check"
            );
        }
        Ok(reg)
    }
}
