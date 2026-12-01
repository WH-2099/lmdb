use crate::{
    config::{Registry, digest},
    extract,
    fetch::{Batch, object},
    reader::Reader,
};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use std::{collections::BTreeSet, fs, path::Path};
use tempfile::NamedTempFile;

const SCHEMA: &str = include_str!("schema.sql");

fn dictionary(db: &Connection, reg: &Registry) -> Result<()> {
    for (id, s) in &reg.sources {
        db.execute(
            "INSERT INTO source VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                id,
                s.publisher,
                s.host,
                s.entry,
                s.scope,
                s.access,
                s.retention
            ],
        )?;
    }
    for (id, s) in &reg.subjects {
        extract::subject(db, id, &s.kind, &s.label)?;
    }
    for (id, f) in &reg.fields {
        db.execute(
            "INSERT INTO field_def VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                id,
                f.kind.name(),
                f.scheme,
                f.unit,
                f.definition,
                f.scope,
                f.basis
            ],
        )?;
    }
    for (scheme, terms) in &reg.terms {
        for (code, term) in terms {
            let (label, definition) = term.describe(code);
            db.execute(
                "INSERT INTO term(scheme,code,label,definition) VALUES (?1,?2,?3,?4)",
                params![scheme, code, label, definition],
            )?;
        }
    }
    let pairs: BTreeSet<_> = reg
        .targets
        .iter()
        .map(|t| (&t.source, &t.profile))
        .collect();
    for (src, profile) in pairs {
        for rule in &reg.profiles[profile].rules {
            db.execute(
                "INSERT INTO source_field_map VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![
                    src,
                    profile,
                    rule.path,
                    rule.field,
                    rule.default.as_ref().map(serde_json::Value::to_string),
                    rule.default_basis,
                    rule.protected_parent_keys
                        .as_ref()
                        .map(serde_json::to_string)
                        .transpose()?
                ],
            )?;
            for (raw, term) in &rule.aliases {
                db.execute(
                    "INSERT INTO term_alias VALUES (?1,?2,?3,?4,?5,?6,?7)",
                    params![
                        src,
                        profile,
                        rule.path,
                        rule.field,
                        raw,
                        reg.fields[&rule.field].scheme,
                        term
                    ],
                )?;
            }
        }
    }
    let mut table = "";
    for line in SCHEMA.lines() {
        let Some((ddl, note)) = line.split_once("--") else {
            continue;
        };
        let ddl = ddl.trim();
        let note = note.trim();
        if ddl.starts_with("CREATE TABLE ") || ddl.starts_with("CREATE VIEW ") {
            table = ddl
                .split_whitespace()
                .nth(2)
                .context("missing table name")?;
            db.execute("INSERT INTO table_doc VALUES (?1,?2)", (table, note))?;
        } else {
            let column = ddl
                .split_whitespace()
                .next()
                .context("missing documented column")?
                .trim_end_matches(',');
            let (description, null) = note
                .split_once(" | ")
                .map_or((note, None), |(a, b)| (a, Some(b)));
            db.execute(
                "INSERT INTO column_doc VALUES (?1,?2,?3,?4)",
                params![table, column, description, null],
            )?;
        }
    }
    Ok(())
}

pub fn verify(path: &Path) -> Result<()> {
    let reader = Reader::open(path)?;
    let db = &reader.db;
    db.prepare(
        "SELECT m.state, m.value, e.target_id, e.locator, e.anchor
         FROM model_field m JOIN model_field_evidence e USING (subject_id, field_code, condition)
         LIMIT 0",
    )
    .context("checking required catalog views")?;
    let integrity: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    ensure!(integrity == "ok", "integrity check: {integrity}");
    ensure!(
        !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "broken foreign key"
    );
    let columns = "SELECT m.name, p.name FROM sqlite_schema m JOIN pragma_table_xinfo(m.name) p
                   WHERE m.type IN ('table','view') AND m.name NOT GLOB 'sqlite_*'";
    let docs = "SELECT table_name,column_name FROM column_doc";
    for sql in [
        format!("{columns} EXCEPT {docs}"),
        format!("{docs} EXCEPT {columns}"),
    ] {
        ensure!(
            !db.prepare(&sql)?.exists([])?,
            "incomplete or obsolete column documentation"
        );
    }
    let obsolete = db.prepare("SELECT table_name FROM table_doc
                               EXCEPT SELECT name FROM sqlite_schema WHERE type IN ('table','view')")?.exists([])?;
    ensure!(!obsolete, "obsolete table documentation");
    Ok(())
}

fn apply_reviews(db: &Connection, reg: &Registry, batch: &Batch) -> Result<()> {
    for review in &reg.reviews {
        let obs = &batch.observations[&review.target];
        let applies = obs.acquired() && obs.sha256.as_deref() == Some(&review.sha256);
        db.execute(
            "INSERT INTO review_scope VALUES (?1,?2,?3,?4,?5)",
            params![
                review.target,
                review.sha256,
                review.locator,
                review.field,
                applies
            ],
        )?;
        if applies {
            let (count, statement): (i64, Option<i64>) = db.query_row(
                "SELECT count(*), min(statement_id) FROM statement JOIN fragment USING (fragment_id)
                 WHERE target_id = ?1 AND statement.locator = ?2 AND field_code = ?3",
                params![review.target, review.locator, review.field],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            ensure!(
                count == 1,
                "manual review must resolve to exactly one statement"
            );
            for d in &review.decisions {
                db.execute(
                    "INSERT INTO binding(statement_id,subject_id,role,status,anchor,reason)
                     VALUES (?1,?2,?3,?4,?5,?6)",
                    params![statement, d.subject, d.role, d.status, d.anchor, d.reason],
                )?;
            }
        }
    }
    Ok(())
}

fn acceptance(db: &Connection, reg: &Registry, batch: &Batch) -> Result<()> {
    for check in &reg.checks {
        if !batch.observations[&check.target].acquired() {
            continue;
        }
        let found = db
            .prepare_cached(
                "SELECT 1 FROM model_field_evidence
             WHERE target_id = ?1 AND field_code = ?2 AND subject_id = ?3 AND value_json = ?4
               AND state IN ('known','default')",
            )?
            .exists(params![
                check.target,
                check.field,
                check.subject,
                check.value.to_string()
            ])?;
        ensure!(
            found != check.forbidden,
            "attribution check failed for {} / {} / {} / {} (forbidden={})",
            check.target,
            check.subject,
            check.field,
            check.value,
            check.forbidden
        );
    }
    Ok(())
}

pub fn build(batch_dir: &Path, output: &Path, override_registry: Option<&Path>) -> Result<()> {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    ensure!(
        !parent
            .canonicalize()?
            .starts_with(batch_dir.canonicalize()?),
        "write the delivery outside the capture directory"
    );
    let (mut batch, captured) = Batch::load(batch_dir)?;
    let batch_digest = digest(&serde_json::to_vec_pretty(&batch)?);
    let (registry, revision) = if let Some(path) = override_registry {
        let bytes = fs::read(path)?;
        let reg = Registry::parse(&bytes)?;
        ensure!(
            reg.targets == captured.targets && reg.sources == captured.sources,
            "replay requires the same retrieval plan and retention policy"
        );
        (reg, digest(&bytes))
    } else {
        (captured, batch.registry_sha256.clone())
    };
    let file = NamedTempFile::new_in(parent)?;
    let mut db = Connection::open(file.path())?;
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=DELETE;")?;
    let tx = db.transaction()?;
    tx.execute_batch(SCHEMA)?;
    dictionary(&tx, &registry)?;
    for target in &registry.targets {
        let obs = batch
            .observations
            .get_mut(&target.id)
            .context("undeclared observation")?;
        let capture_status = obs.status.clone();
        let bytes = obs
            .sha256
            .as_ref()
            .map(|sha| object(batch_dir, sha))
            .transpose()?;
        if revision != batch.registry_sha256
            && (obs.acquired() || obs.status == "invalid")
            && let Some(bytes) = &bytes
        {
            match extract::count(&registry, target, bytes) {
                Ok(n) => {
                    obs.status = if n == 0 { "empty" } else { "ok" }.into();
                    obs.records = Some(n as u64);
                    obs.detail = None;
                }
                Err(err) => {
                    obs.status = "invalid".into();
                    obs.records = None;
                    obs.detail = Some(format!("{err:#}"));
                }
            }
        }
        ensure!(
            !target.required || obs.acquired(),
            "required input {} is {}",
            target.id,
            obs.status
        );
        tx.execute(
            "INSERT INTO observation VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                target.id,
                target.source,
                target.profile,
                target.url,
                target.required,
                target.revision,
                capture_status,
                obs.status,
                obs.fetched_at,
                obs.final_url,
                obs.http_status,
                obs.sha256,
                obs.records.map(i64::try_from).transpose()?,
                obs.detail
            ],
        )?;
        if let Some(bytes) = bytes {
            if obs.acquired() {
                let n = extract::ingest(&tx, &registry, target, &bytes)
                    .with_context(|| format!("interpreting {}", target.id))?;
                if revision == batch.registry_sha256 {
                    ensure!(
                        Some(n as u64) == obs.records,
                        "record count changed for {}",
                        target.id
                    );
                }
                tx.execute(
                    "UPDATE observation SET record_count=?1 WHERE target_id=?2",
                    params![n as i64, target.id],
                )?;
            }
        } else {
            ensure!(
                !obs.acquired(),
                "acquired input missing digest: {}",
                target.id
            );
        }
    }
    apply_reviews(&tx, &registry, &batch)?;
    acceptance(&tx, &registry, &batch)?;
    tx.execute("INSERT INTO catalog_meta SELECT 1,?1,?2,?3,min(fetched_at),max(fetched_at) FROM observation",
        params![revision,batch.registry_sha256,batch_digest])?;
    tx.commit()?;
    db.close().map_err(|(_, e)| e)?;
    verify(file.path())?;
    file.as_file().sync_all()?;
    file.persist(output)?;
    #[cfg(unix)]
    fs::File::open(parent)?.sync_all()?;
    Ok(())
}
