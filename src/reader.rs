use anyhow::{Result, ensure};
use rusqlite::{Connection, OpenFlags, params};
use serde_json::Value;
use std::path::Path;

pub struct Reader {
    pub(crate) db: Connection,
}

#[derive(Debug, PartialEq)]
pub struct ReadValue {
    pub value: Value,
    pub origin: &'static str,
}

impl Reader {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let (count, major): (i64, Option<i64>) = db.query_row(
            "SELECT count(*),min(format_major) FROM catalog_meta",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            count == 1 && major == Some(1),
            "unsupported catalog format {major:?}"
        );
        Ok(Self { db })
    }

    pub fn has_column(&self, table: &str, column: &str) -> Result<bool> {
        Ok(self
            .db
            .prepare("SELECT 1 FROM pragma_table_xinfo(?1) WHERE name=?2")?
            .exists((table, column))?)
    }

    /// Read the reported value when confirmed sources agree. A list may contain examples only.
    pub fn value(
        &self,
        subject: &str,
        field: &str,
        condition: &str,
        known: &[&str],
    ) -> Result<Option<ReadValue>> {
        let mut q = self.db.prepare(
            "SELECT e.value_json, e.state, d.kind
             FROM model_field_evidence e JOIN field_def d USING (field_code)
             WHERE e.subject_id = ?1 AND e.field_code = ?2 AND e.condition = ?3
               AND e.state IN ('known', 'default')",
        )?;
        let mut rows = q.query(params![subject, field, condition])?;
        let mut value = None;
        let mut origin = "default";
        while let Some(row) = rows.next()? {
            let v: Value = serde_json::from_str(&row.get::<_, String>(0)?)?;
            let kind: String = row.get(2)?;
            let readable = match kind.as_str() {
                "term" => v.as_str().is_some_and(|s| known.contains(&s)),
                "set" | "sequence" => v.as_array().is_some_and(|arr| {
                    arr.iter()
                        .all(|x| x.as_str().is_some_and(|s| known.contains(&s)))
                }),
                "text" | "integer" | "boolean" | "number" => true,
                _ => false,
            };
            if !readable || value.as_ref().is_some_and(|old| old != &v) {
                return Ok(None);
            }
            if row.get::<_, String>(1)? == "known" {
                origin = "source";
            }
            value = Some(v);
        }
        Ok(value.map(|value| ReadValue { value, origin }))
    }

    /// Return membership, or unknown when evidence conflicts or cannot establish an answer.
    pub fn supports(
        &self,
        subject: &str,
        field: &str,
        condition: &str,
        code: &str,
        known: &[&str],
    ) -> Result<Option<bool>> {
        if !known.contains(&code) {
            return Ok(None);
        }
        let mut q = self.db.prepare(
            "SELECT s.statement_id, s.source_exhaustive, s.mapping_complete
             FROM model_field_evidence e JOIN statement s USING (statement_id)
             JOIN field_def d ON d.field_code = s.field_code
             WHERE e.subject_id = ?1 AND e.field_code = ?2 AND e.condition = ?3 AND d.kind = 'set'",
        )?;
        let mut list = self
            .db
            .prepare("SELECT code FROM member WHERE statement_id=?1 ORDER BY position")?;
        let mut rows = q.query(params![subject, field, condition])?;
        let (mut yes, mut no, mut unknown) = (false, false, false);
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let codes = list
                .query_map([id], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if codes.iter().any(|s| s == code) {
                yes = true;
            } else if row.get::<_, Option<bool>>(1)? == Some(true)
                && row.get::<_, bool>(2)?
                && codes.iter().all(|s| known.contains(&s.as_str()))
            {
                no = true;
            } else {
                unknown = true;
            }
        }
        Ok(match (yes, no, unknown) {
            (true, false, _) => Some(true),
            (false, true, false) => Some(false),
            _ => None,
        })
    }
}
