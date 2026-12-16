use crate::{
    config::{Registry, Target, digest},
    extract,
};
use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::Path,
    time::Duration,
};
use tempfile::NamedTempFile;

const MAX_BODY: u64 = 16 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub version: u32,
    pub registry_sha256: String,
    pub observations: BTreeMap<String, Observation>,
}

#[derive(Default, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub status: String,
    pub fetched_at: Option<String>,
    pub final_url: Option<String>,
    pub http_status: Option<u16>,
    pub sha256: Option<String>,
    pub records: Option<u64>,
    pub detail: Option<String>,
}

impl Observation {
    pub fn acquired(&self) -> bool {
        matches!(self.status.as_str(), "ok" | "empty")
    }
    fn validate(&self, target: &Target) -> Result<()> {
        let started = self.fetched_at.is_some();
        let received = self.http_status.is_some_and(|s| (200..300).contains(&s));
        let saved = self.sha256.as_deref().is_some_and(crate::config::is_digest);
        let valid = match self.status.as_str() {
            "unrequested" => {
                !started
                    && self.http_status.is_none()
                    && self.sha256.is_none()
                    && self.records.is_none()
            }
            "ok" => received && saved && self.records.is_some_and(|n| n > 0),
            "empty" => received && saved && self.records == Some(0),
            "invalid" => received && saved && self.records.is_none(),
            "http_error" => {
                self.http_status.is_some()
                    && !received
                    && self.sha256.is_none()
                    && self.records.is_none()
            }
            "too_large" => received && self.sha256.is_none() && self.records.is_none(),
            "transport_error" => self.sha256.is_none() && self.records.is_none(),
            _ => false,
        };
        ensure!(
            valid
                && (target.enabled || self.status == "unrequested")
                && started == (self.status != "unrequested")
                && self.http_status.is_some() == self.final_url.is_some(),
            "inconsistent capture status for {}",
            target.id
        );
        if let Some(at) = &self.fetched_at {
            chrono::DateTime::parse_from_rfc3339(at).context("invalid observation time")?;
        }
        Ok(())
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().context("missing parent")?;
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

pub fn object(batch: &Path, hash: &str) -> Result<Vec<u8>> {
    ensure!(crate::config::is_digest(hash), "invalid object digest");
    let bytes = fs::read(batch.join("objects").join(hash))
        .with_context(|| format!("missing object {hash}"))?;
    ensure!(digest(&bytes) == hash, "object checksum mismatch: {hash}");
    Ok(bytes)
}

fn save_object(batch: &Path, bytes: &[u8]) -> Result<String> {
    let hash = digest(bytes);
    if object(batch, &hash).is_err() {
        atomic_write(&batch.join("objects").join(&hash), bytes)?;
    }
    Ok(hash)
}

impl Batch {
    pub fn load(path: &Path) -> Result<(Self, Registry)> {
        let m: Self = serde_json::from_slice(&fs::read(path.join("batch.json"))?)?;
        ensure!(m.version == 1, "unsupported capture format {}", m.version);
        let reg = Registry::parse(&object(path, &m.registry_sha256)?)?;
        ensure!(
            m.observations.len() == reg.targets.len()
                && reg
                    .targets
                    .iter()
                    .all(|t| m.observations.contains_key(&t.id)),
            "manifest does not cover its declared targets"
        );
        for t in &reg.targets {
            m.observations[&t.id].validate(t)?;
        }
        Ok((m, reg))
    }
    fn save(&self, path: &Path) -> Result<()> {
        atomic_write(&path.join("batch.json"), &serde_json::to_vec_pretty(self)?)
    }
}

fn request(
    client: &Client,
    path: &Path,
    registry: &Registry,
    target: &Target,
) -> Result<Observation> {
    let mut report = Observation {
        status: "transport_error".into(),
        fetched_at: Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
        ..Default::default()
    };
    let response = match client.get(&target.url).send() {
        Ok(resp) => resp,
        Err(err) => {
            report.detail = Some(err.to_string());
            return Ok(report);
        }
    };
    report.http_status = Some(response.status().as_u16());
    report.final_url = Some(response.url().to_string());
    if !response.status().is_success() {
        report.status = "http_error".into();
        report.detail = Some(response.status().to_string());
        return Ok(report);
    }
    let mut bytes = Vec::new();
    if let Err(err) = response.take(MAX_BODY + 1).read_to_end(&mut bytes) {
        report.detail = Some(err.to_string());
        return Ok(report);
    }
    if bytes.len() as u64 > MAX_BODY {
        report.status = "too_large".into();
        report.detail = Some(format!("body exceeds {MAX_BODY} bytes"));
        return Ok(report);
    }
    report.sha256 = Some(save_object(path, &bytes)?);
    match extract::count(registry, target, &bytes) {
        Ok(n) => {
            report.status = if n == 0 { "empty" } else { "ok" }.into();
            report.records = Some(n as u64);
        }
        Err(err) => {
            report.status = "invalid".into();
            report.detail = Some(format!("{err:#}"));
        }
    }
    Ok(report)
}

pub fn collect(registry_path: &Path, path: &Path) -> Result<()> {
    let registry_bytes = fs::read(registry_path).context("reading source registry")?;
    let mut registry = Registry::parse(&registry_bytes)?;
    fs::create_dir_all(path.join("objects"))?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path.join(".capture.lock"))?;
    lock.try_lock().context("another capture owns this batch")?;
    let mut batch = if path.join("batch.json").try_exists()? {
        let (b, captured) = Batch::load(path)?;
        ensure!(
            captured.targets == registry.targets && captured.sources == registry.sources,
            "retrieval plan changed; start a new batch"
        );
        registry = captured;
        b
    } else {
        Batch {
            version: 1,
            registry_sha256: save_object(path, &registry_bytes)?,
            observations: registry
                .targets
                .iter()
                .map(|t| {
                    (
                        t.id.clone(),
                        Observation {
                            status: "unrequested".into(),
                            ..Default::default()
                        },
                    )
                })
                .collect(),
        }
    };
    batch.save(path)?;
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(concat!(
            env!("CARGO_PKG_NAME"),
            "/",
            env!("CARGO_PKG_VERSION_MAJOR")
        ))
        .build()?;
    for target in &registry.targets {
        let obs = &batch.observations[&target.id];
        if !target.enabled
            || (obs.acquired()
                && obs
                    .sha256
                    .as_ref()
                    .is_some_and(|sha| object(path, sha).is_ok()))
        {
            continue;
        }
        let report = request(&client, path, &registry, target)?;
        eprintln!(
            "{} {}{}",
            target.id,
            report.status,
            report
                .detail
                .as_ref()
                .map(|s| format!(" ({s})"))
                .unwrap_or_default()
        );
        batch.observations.insert(target.id.clone(), report);
        batch.save(path)?;
    }
    let missing: Vec<_> = registry
        .targets
        .iter()
        .filter(|t| t.required && !batch.observations[&t.id].acquired())
        .map(|t| &t.id)
        .collect();
    if !missing.is_empty() {
        bail!("required sources unavailable: {missing:?}");
    }
    Ok(())
}
