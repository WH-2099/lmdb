use crate::config::{Decision, DocumentRule, Kind, Layout, Registry, Target};
use anyhow::{Context, Result, ensure};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use std::collections::BTreeSet;

pub struct Claim {
    pub fragment: String,
    pub locator: String,
    pub name: Option<String>,
    pub field: String,
    pub raw: String,
    pub value: Option<Value>,
    pub condition: String,
    pub bindings: Vec<Decision>,
}

fn clean(s: &str) -> String {
    s.replace('\u{2011}', "-")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn text(node: ElementRef<'_>) -> String {
    clean(&node.text().collect::<String>())
}

fn value(kind: Kind, raw: &str, scale: i64) -> Result<Value> {
    let normalized = raw.replace(',', "");
    match kind {
        Kind::Integer => Ok(Value::from(
            normalized
                .parse::<i64>()?
                .checked_mul(scale)
                .context("numeric overflow")?,
        )),
        Kind::Number => crate::extract::numeric(&serde_json::to_value(
            normalized.parse::<f64>()? * scale as f64,
        )?)
        .context("invalid numeric claim"),
        Kind::Text if scale == 1 => Ok(Value::String(raw.to_owned())),
        _ => anyhow::bail!("unsupported document value kind or scale"),
    }
}

#[derive(Clone)]
struct Cell {
    text: String,
    locator: String,
}
type Grid = Vec<Vec<Option<Cell>>>;

fn grid(table: ElementRef<'_>, number: usize, tr: &Selector) -> Result<Grid> {
    let mut rows: Grid = Vec::new();
    for (r, row) in table
        .select(tr)
        .filter(|row| {
            row.ancestors()
                .filter_map(ElementRef::wrap)
                .find(|e| e.value().name() == "table")
                .is_some_and(|e| e.id() == table.id())
        })
        .enumerate()
    {
        if rows.len() <= r {
            rows.resize(r + 1, Vec::new());
        }
        let mut col = 0;
        for (physical, node) in row
            .child_elements()
            .filter(|n| matches!(n.value().name(), "td" | "th"))
            .enumerate()
        {
            while rows[r].get(col).is_some_and(Option::is_some) {
                col += 1;
            }
            let span = |key| -> Result<usize> {
                let n = node.attr(key).unwrap_or("1").parse::<usize>()?;
                ensure!((1..=128).contains(&n), "unsupported table span");
                Ok(n)
            };
            let width = span("colspan")?;
            let height = span("rowspan")?;
            ensure!(col + width <= 512, "table too wide");
            let cell = Cell {
                text: text(node),
                locator: format!("table[{}]/tr[{}]/cell[{}]", number + 1, r + 1, physical + 1),
            };
            if rows.len() < r + height {
                rows.resize(r + height, Vec::new());
            }
            for line in &mut rows[r..r + height] {
                if line.len() < col + width {
                    line.resize(col + width, None);
                }
                for slot in &mut line[col..col + width] {
                    ensure!(slot.is_none(), "overlapping table spans");
                    *slot = Some(cell.clone());
                }
            }
            col += width;
        }
    }
    Ok(rows)
}

fn index(row: &[Option<Cell>], header: &str) -> Result<Option<usize>> {
    let mut matches = row
        .iter()
        .enumerate()
        .filter(|(_, c)| c.as_ref().is_some_and(|c| c.text == header))
        .map(|(i, _)| i);
    let first = matches.next();
    ensure!(matches.next().is_none(), "ambiguous header {header}");
    Ok(first)
}

pub fn claims(reg: &Registry, target: &Target, bytes: &[u8]) -> Result<Vec<Claim>> {
    let input = std::str::from_utf8(bytes)?;
    let mut tables = Vec::new();
    let mut passages = Vec::new();
    let mut heading_location = None;
    if reg.profiles[&target.profile].layout == Layout::Html {
        let html = Html::parse_document(input);
        let table = Selector::parse("table").unwrap();
        let tr = Selector::parse("tr").unwrap();
        let cells = Selector::parse("th, td").unwrap();
        for (n, node) in html.select(&table).enumerate() {
            let labels: BTreeSet<_> = node.select(&cells).map(text).collect();
            let has_reviewed_columns = reg.documents[&target.id].iter().any(|rule| {
                matches!(rule, DocumentRule::Table { row_header, column, .. }
                    if labels.contains(row_header) && labels.contains(column))
            });
            if has_reviewed_columns {
                tables.push(grid(node, n, &tr)?);
            }
        }
        for (n, p) in html.select(&Selector::parse("p").unwrap()).enumerate() {
            passages.push((format!("p[{}]", n + 1), text(p)));
        }
    } else {
        passages.extend(
            input
                .lines()
                .enumerate()
                .map(|(n, line)| (format!("line[{}]", n + 1), clean(line))),
        );
        if let Some(heading) = &target.heading {
            let mut matches = passages.iter().filter(|(_, line)| line == heading);
            let (loc, _) = matches.next().context("reviewed model heading missing")?;
            ensure!(matches.next().is_none(), "ambiguous model heading");
            heading_location = Some(format!("{loc} {heading}"));
        }
    }
    let mut claims = Vec::new();
    for rule in &reg.documents[&target.id] {
        match rule {
            DocumentRule::Table {
                row_header,
                column,
                rows,
                field,
                condition,
                currency_prefix,
            } => {
                let mut found = BTreeSet::new();
                for table in &tables {
                    let mut headings = None;
                    for row in table {
                        if let (Some(a), Some(b)) = (index(row, row_header)?, index(row, column)?) {
                            headings = Some((a, b));
                            continue;
                        }
                        let Some((a, b)) = headings else { continue };
                        let Some(owner) = row.get(a).and_then(Option::as_ref) else {
                            continue;
                        };
                        let Some(subject) = rows.get(&owner.text) else {
                            continue;
                        };
                        ensure!(
                            found.insert(owner.text.clone()),
                            "duplicate row {}",
                            owner.text
                        );
                        let cell = row
                            .get(b)
                            .and_then(Option::as_ref)
                            .context("missing reviewed table cell")?;
                        let raw = if let Some(prefix) = currency_prefix {
                            let decimal = cell
                                .text
                                .strip_prefix(prefix)
                                .context("published currency changed")?;
                            ensure!(
                                decimal.split('.').count() <= 2
                                    && decimal.split('.').all(|part| !part.is_empty()
                                        && part.bytes().all(|b| b.is_ascii_digit())),
                                "invalid decimal quote"
                            );
                            decimal
                        } else {
                            &cell.text
                        };
                        claims.push(Claim {
                            fragment: owner.locator.clone(),
                            locator: cell.locator.clone(),
                            name: Some(owner.text.clone()),
                            field: field.clone(),
                            value: Some(value(reg.fields[field].kind, raw, 1)?),
                            raw: cell.text.clone(),
                            condition: condition.clone().unwrap_or_default(),
                            bindings: vec![Decision {
                                subject: subject.clone(),
                                role: "subject".into(),
                                status: "confirmed".into(),
                                anchor: owner.locator.clone(),
                                reason: format!(
                                    "Reviewed row '{}' and column '{}'",
                                    owner.text, column
                                ),
                            }],
                        });
                    }
                }
                ensure!(
                    found.len() == rows.len(),
                    "missing reviewed row in {row_header}/{column}"
                );
            }
            DocumentRule::Passage {
                anchors,
                text_sha256,
                pattern,
                scale,
                field,
                condition,
                bindings,
            } => {
                let mut candidates = passages
                    .iter()
                    .filter(|(_, s)| anchors.iter().all(|anchor| s.contains(anchor)));
                let (locator, body) = candidates.next().context("reviewed passage missing")?;
                ensure!(candidates.next().is_none(), "ambiguous reviewed passage");
                let reviewed = text_sha256
                    .as_ref()
                    .is_none_or(|expected| crate::config::digest(body.as_bytes()) == *expected);
                let re = Regex::new(pattern)?;
                let mut matches = re.captures_iter(body);
                let cap = matches
                    .next()
                    .context("reviewed value missing in passage")?;
                ensure!(
                    matches.next().is_none(),
                    "ambiguous value in reviewed passage"
                );
                let raw = cap.get(1).context("empty capture")?.as_str();
                for decision in bindings {
                    ensure!(
                        body.contains(&decision.anchor),
                        "subject anchor missing: {}",
                        decision.anchor
                    );
                }
                let mut resolved = bindings.clone();
                if !reviewed {
                    for d in &mut resolved {
                        d.status = "candidate".into();
                        d.reason = "Wording changed since this passage was reviewed".into();
                    }
                }
                if let Some(heading) = &heading_location {
                    for d in &mut resolved {
                        d.anchor = format!("{heading}; {locator} {}", d.anchor);
                    }
                }
                claims.push(Claim {
                    fragment: locator.clone(),
                    locator: format!(
                        "{locator}/normalized_text_bytes[{}..{}]",
                        cap.get(1).unwrap().start(),
                        cap.get(1).unwrap().end()
                    ),
                    name: None,
                    field: field.clone(),
                    value: if reviewed {
                        Some(value(reg.fields[field].kind, raw, scale.unwrap_or(1))?)
                    } else {
                        None
                    },
                    raw: raw.into(),
                    condition: condition.clone().unwrap_or_default(),
                    bindings: resolved,
                });
            }
        }
    }
    Ok(claims)
}
