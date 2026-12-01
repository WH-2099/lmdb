use crate::{
    config::{Decision, Field, Kind, Layout, Profile, Registry, Rule, Target},
    document,
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn escape(s: &str) -> String {
    s.replace('~', "~0").replace('/', "~1")
}
fn join(root: &str, key: &str) -> String {
    format!("{root}/{}", escape(key))
}
fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(a) if a.is_empty() => "empty_array",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

struct Record<'a> {
    locator: String,
    key: Option<&'a str>,
    body: &'a Value,
}

fn native_id<'a>(profile: &Profile, record: &Record<'a>) -> Option<std::borrow::Cow<'a, str>> {
    let value = record.body.pointer(profile.id_path.as_deref()?)?;
    match value {
        Value::String(s) if !s.is_empty() => Some(s.as_str().into()),
        Value::Number(n) if n.is_u64() => Some(n.to_string().into()),
        _ => None,
    }
}

fn records<'a>(target: &Target, profile: &Profile, data: &'a Value) -> Result<Vec<Record<'a>>> {
    for (path, expected) in &target.guards {
        ensure!(
            data.pointer(path) == Some(expected),
            "identity or shape guard failed at {path}"
        );
    }
    let root = data
        .pointer(&profile.root)
        .context("missing source envelope")?;
    let at = &profile.root;
    Ok(match profile.layout {
        Layout::One => {
            ensure!(root.is_object(), "expected one object");
            vec![Record {
                locator: at.clone(),
                key: None,
                body: root,
            }]
        }
        Layout::List => root
            .as_array()
            .context("expected record array")?
            .iter()
            .enumerate()
            .map(|(i, body)| Record {
                locator: join(at, &i.to_string()),
                key: None,
                body,
            })
            .collect(),
        Layout::Map => root
            .as_object()
            .context("expected record map")?
            .iter()
            .map(|(k, body)| Record {
                locator: join(at, k),
                key: Some(k),
                body,
            })
            .collect(),
        _ => anyhow::bail!("expected JSON profile"),
    })
}

pub fn count(reg: &Registry, target: &Target, bytes: &[u8]) -> Result<usize> {
    let profile = &reg.profiles[&target.profile];
    if matches!(profile.layout, Layout::Html | Layout::Markdown) {
        return Ok(document::claims(reg, target, bytes)?
            .into_iter()
            .map(|c| c.fragment)
            .collect::<BTreeSet<_>>()
            .len());
    }
    let data = serde_json::from_slice(bytes)?;
    Ok(records(target, profile, &data)?.len())
}

type Inventory = BTreeMap<(String, &'static str), (usize, usize, String)>;

fn inventory(
    v: &Value,
    path: &str,
    at: &str,
    summary: &mut Inventory,
    seen: &mut BTreeSet<(String, &'static str)>,
) {
    if !path.is_empty() {
        let key = (path.to_owned(), kind(v));
        let first = seen.insert(key.clone());
        let stat = summary.entry(key).or_insert_with(|| (0, 0, at.into()));
        stat.0 += usize::from(first);
        stat.1 += 1;
    }
    match v {
        Value::Object(obj) => {
            for (k, child) in obj {
                let logical = format!("{path}/{}", escape(k).replace('*', "~2"));
                inventory(child, &logical, &join(at, k), summary, seen);
            }
        }
        Value::Array(arr) => {
            for (n, child) in arr.iter().enumerate() {
                inventory(
                    child,
                    &format!("{path}/*"),
                    &join(at, &n.to_string()),
                    summary,
                    seen,
                );
            }
        }
        _ => {}
    }
}

struct Reading {
    state: &'static str,
    value: Option<Value>,
    members: Vec<(usize, String)>,
    unknown: Vec<(usize, Option<String>)>,
}
impl Reading {
    fn empty(state: &'static str) -> Self {
        Self {
            state,
            value: None,
            members: vec![],
            unknown: vec![],
        }
    }
    fn complete(&self) -> bool {
        matches!(self.state, "known" | "default")
    }
}

pub(crate) fn numeric(v: &Value) -> Option<Value> {
    if let Some(i) = v.as_i64() {
        return Some(i.into());
    }
    if v.is_u64() {
        return None;
    }
    let n = v.as_f64()?;
    if n.fract() == 0.0 && n >= i64::MIN as f64 && n < -(i64::MIN as f64) {
        return Some((n as i64).into());
    }
    Some(v.clone())
}

fn interpret(raw: Option<&Value>, parent_observed: bool, rule: &Rule, field: &Field) -> Reading {
    let (v, origin) = match raw {
        Some(Value::Null) => return Reading::empty("null"),
        Some(v) => (v, "known"),
        None if parent_observed && rule.default.is_some() => {
            (rule.default.as_ref().unwrap(), "default")
        }
        None => return Reading::empty("missing"),
    };
    let v = if rule.quantity {
        let Some(obj) = v.as_object() else {
            return Reading::empty("invalid");
        };
        if obj.len() != 2 || obj.get("unit").and_then(Value::as_str) != field.unit.as_deref() {
            return Reading::empty("invalid");
        }
        let Some(n) = obj.get("value") else {
            return Reading::empty("invalid");
        };
        n
    } else {
        v
    };
    let mut r = Reading::empty(origin);
    if matches!(field.kind, Kind::Term | Kind::Set | Kind::Sequence) {
        let values = if field.kind == Kind::Term {
            std::slice::from_ref(v)
        } else if let Some(arr) = v.as_array() {
            arr.as_slice()
        } else {
            return Reading::empty("invalid");
        };
        for (i, raw) in values.iter().enumerate() {
            if let Some(code) = raw.as_str().and_then(|s| rule.aliases.get(s)) {
                r.members.push((i, code.clone()));
            } else {
                r.unknown.push((
                    i,
                    raw.as_str().filter(|s| s.len() <= 256).map(str::to_owned),
                ));
            }
        }
        if !r.unknown.is_empty() {
            r.state = if r.members.is_empty() {
                "unmapped"
            } else {
                "partial"
            };
            return r;
        }
        let mut codes: Vec<_> = r.members.iter().map(|(_, s)| s.clone()).collect();
        if field.kind == Kind::Set {
            codes.sort();
            codes.dedup();
        }
        r.value = Some(if field.kind == Kind::Term {
            Value::String(codes.remove(0))
        } else {
            Value::from(codes)
        });
    } else {
        let valid = match field.kind {
            Kind::Text => v.is_string(),
            Kind::Integer => v.as_i64().is_some(),
            Kind::Number => v.is_number(),
            Kind::Boolean => v.is_boolean(),
            _ => unreachable!(),
        };
        if !valid {
            return Reading::empty("invalid");
        }
        r.value = if field.kind == Kind::Number {
            numeric(v)
        } else {
            Some(v.clone())
        };
        if r.value.is_none() {
            return Reading::empty("invalid");
        }
    }
    r
}

pub(crate) fn valid_default(rule: &Rule, field: &Field) -> bool {
    interpret(None, true, rule, field).state == "default"
}

pub fn subject(db: &Connection, id: &str, kind: &str, label: &str) -> Result<()> {
    db.prepare_cached("INSERT INTO subject VALUES (?1,?2,?3) ON CONFLICT(subject_id) DO NOTHING")?
        .execute((id, kind, label))?;
    let matches: bool = db
        .prepare_cached("SELECT kind=?2 FROM subject WHERE subject_id=?1")?
        .query_row((id, kind), |r| r.get(0))?;
    ensure!(matches, "subject kind changed: {id}");
    Ok(())
}

fn fragment(db: &Connection, target: &Target, locator: &str, name: Option<&str>) -> Result<i64> {
    db.prepare_cached("INSERT INTO fragment(target_id,locator,native_name) VALUES (?1,?2,?3) ON CONFLICT(target_id,locator) DO NOTHING")?.execute((&target.id,locator,name))?;
    Ok(db
        .prepare_cached("SELECT fragment_id FROM fragment WHERE target_id=?1 AND locator=?2")?
        .query_row((&target.id, locator), |r| r.get(0))?)
}

struct Evidence<'a> {
    fragment: i64,
    field: &'a str,
    locator: &'a str,
    raw: Option<&'a Value>,
    condition: &'a str,
    exhaustive: Option<bool>,
}

fn store(
    db: &Connection,
    reg: &Registry,
    evidence: Evidence<'_>,
    reading: &Reading,
    bindings: &[Decision],
) -> Result<()> {
    let e = evidence;
    // Unexpected structured values can contain unrelated properties. Keep them in the original.
    let raw = e
        .raw
        .filter(|v| match v {
            Value::Object(_) => false,
            Value::Array(items) => items
                .iter()
                .all(|item| !item.is_object() && !item.is_array()),
            _ => true,
        })
        .map(Value::to_string)
        .filter(|s| s.len() <= 4096);
    db.prepare_cached(
        "INSERT INTO statement(fragment_id, field_code, locator, raw_form, raw_json, state,
                               value_json, condition, source_exhaustive, mapping_complete)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
    )?
    .execute(params![
        e.fragment,
        e.field,
        e.locator,
        e.raw.map(kind).unwrap_or("missing"),
        raw,
        reading.state,
        reading.value.as_ref().map(Value::to_string),
        e.condition,
        e.exhaustive,
        reading.complete()
    ])?;
    let id = db.last_insert_rowid();
    for binding in bindings {
        db.prepare_cached("INSERT INTO binding(statement_id,subject_id,role,status,anchor,reason) VALUES (?1,?2,?3,?4,?5,?6)")?
            .execute(params![id,binding.subject,binding.role,binding.status,binding.anchor,binding.reason])?;
    }
    for (position, code) in &reading.members {
        db.prepare_cached("INSERT INTO member VALUES (?1,?2,?3,?4,?5)")?
            .execute(params![
                id,
                e.field,
                *position as i64,
                reg.fields[e.field].scheme,
                code
            ])?;
    }
    for (position, raw) in &reading.unknown {
        db.prepare_cached("INSERT INTO unmapped_term VALUES (?1,?2,?3)")?
            .execute(params![id, *position as i64, raw])?;
    }
    Ok(())
}

fn bind_record(
    db: &Connection,
    reg: &Registry,
    target: &Target,
    profile: &Profile,
    record: &Record<'_>,
) -> Result<Option<Decision>> {
    let obj = record.body;
    if !obj.is_object() {
        return Ok(None);
    }
    let name = native_id(profile, record);
    if profile.id_path.is_some() && name.is_none()
        || record.key.zip(name.as_deref()).is_some_and(|(k, n)| k != n)
    {
        return Ok(None);
    }
    let native = name.as_deref().or(record.key);
    let (id, kind, label) = if let Some(id) = &target.subject {
        let registered = &reg.subjects[id];
        (
            id.clone(),
            registered.kind.as_str(),
            registered.label.as_str(),
        )
    } else if let (Some(native), Some(namespace), Some(kind)) =
        (native, &profile.namespace, &profile.subject_kind)
    {
        let label = profile
            .label_path
            .as_ref()
            .and_then(|p| obj.pointer(p))
            .and_then(Value::as_str)
            .unwrap_or(native);
        (format!("{namespace}/{native}"), kind.as_str(), label)
    } else {
        return Ok(None);
    };
    subject(db, &id, kind, label)?;
    if let (Some(namespace), Some(native)) = (&profile.namespace, native) {
        db.prepare_cached(
            "INSERT INTO external_id VALUES (?1,?2,?3) ON CONFLICT(namespace,native_id) DO NOTHING",
        )?
        .execute((namespace, native, &id))?;
        let same: bool = db
            .prepare_cached(
                "SELECT subject_id=?3 FROM external_id WHERE namespace=?1 AND native_id=?2",
            )?
            .query_row((namespace, native, &id), |r| r.get(0))?;
        ensure!(same, "two subjects assigned to {namespace}/{native}");
    }
    let (anchor, reason) = if let Some(p) = &profile.id_path {
        (format!("{}{p}", record.locator), "Native ID in this object")
    } else if record.key.is_some() {
        (record.locator.clone(), "Native catalog key")
    } else {
        (
            target.url.clone(),
            "Reviewed source target and object guards",
        )
    };
    Ok(Some(Decision {
        subject: id,
        role: "subject".into(),
        status: "confirmed".into(),
        anchor,
        reason: reason.into(),
    }))
}

fn references(
    db: &Connection,
    fragment: i64,
    owner: &str,
    profile: &Profile,
    record: &Record<'_>,
) -> Result<()> {
    for link in &profile.links {
        let Some(v) = record.body.pointer(&link.path) else {
            continue;
        };
        let at = format!("{}{}", record.locator, link.path);
        let values: Vec<_> = match v {
            Value::String(s) if !link.object_values => vec![(at, s.as_str())],
            Value::Array(arr) if !link.object_values => arr
                .iter()
                .enumerate()
                .filter_map(|(n, v)| v.as_str().map(|s| (join(&at, &n.to_string()), s)))
                .collect(),
            Value::Object(obj) if link.object_values => obj
                .iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (join(&at, k), s)))
                .collect(),
            _ => continue,
        };
        for (locator, name) in values {
            if name.is_empty() {
                continue;
            }
            let id = format!("{}/{name}", link.namespace);
            subject(db, &id, &link.kind, name)?;
            db.prepare_cached(
                "INSERT INTO subject_reference VALUES (?1,?2,?3,?4,?5) ON CONFLICT DO NOTHING",
            )?
            .execute(params![fragment, owner, link.relation, id, locator])?;
        }
    }
    Ok(())
}

pub fn ingest(db: &Connection, reg: &Registry, target: &Target, bytes: &[u8]) -> Result<usize> {
    let p = &reg.profiles[&target.profile];
    if matches!(p.layout, Layout::Html | Layout::Markdown) {
        let claims = document::claims(reg, target, bytes)?;
        let mut seen = BTreeSet::new();
        for c in claims {
            seen.insert(c.fragment.clone());
            let id = fragment(db, target, &c.fragment, c.name.as_deref())?;
            let raw = Value::String(c.raw);
            let reading = Reading {
                state: if c.value.is_some() {
                    "known"
                } else {
                    "invalid"
                },
                value: c.value,
                members: vec![],
                unknown: vec![],
            };
            store(
                db,
                reg,
                Evidence {
                    fragment: id,
                    field: &c.field,
                    locator: &c.locator,
                    raw: Some(&raw),
                    condition: &c.condition,
                    exhaustive: None,
                },
                &reading,
                &c.bindings,
            )?;
        }
        return Ok(seen.len());
    }
    let data: Value = serde_json::from_slice(bytes)?;
    let records = records(target, p, &data)?;
    let count = records.len();
    let mut summary = Inventory::new();
    for record in records {
        inventory(
            record.body,
            "",
            &record.locator,
            &mut summary,
            &mut BTreeSet::new(),
        );
        let native = native_id(p, &record);
        let f = fragment(
            db,
            target,
            &record.locator,
            native.as_deref().or(record.key),
        )?;
        let owner = bind_record(db, reg, target, p, &record)?;
        if let Some(owner) = &owner {
            references(db, f, &owner.subject, p, &record)?;
        }
        for rule in &p.rules {
            let raw = record.body.pointer(&rule.path);
            let parent = rule.path.rsplit_once('/').unwrap().0;
            let parent = record.body.pointer(parent).and_then(Value::as_object);
            let unknown_qualifier = parent
                .zip(rule.protected_parent_keys.as_ref())
                .is_some_and(|(obj, keys)| obj.keys().any(|k| !keys.contains(k)));
            let reading = if unknown_qualifier {
                Reading::empty("invalid")
            } else {
                interpret(raw, parent.is_some(), rule, &reg.fields[&rule.field])
            };
            let exhaustive = rule.exhaustive.or_else(|| {
                rule.exhaustive_path
                    .as_ref()
                    .and_then(|p| record.body.pointer(p))
                    .and_then(Value::as_bool)
            });
            store(
                db,
                reg,
                Evidence {
                    fragment: f,
                    field: &rule.field,
                    locator: &format!("{}{}", record.locator, rule.path),
                    raw,
                    condition: rule.condition.as_deref().unwrap_or(""),
                    exhaustive,
                },
                &reading,
                owner.as_slice(),
            )?;
        }
    }
    let mut insert = db.prepare_cached("INSERT INTO field_inventory VALUES (?1,?2,?3,?4,?5,?6)")?;
    for ((path, kind), (records, n, at)) in summary {
        insert.execute(params![target.id, path, kind, records as i64, n as i64, at])?;
    }
    Ok(count)
}
