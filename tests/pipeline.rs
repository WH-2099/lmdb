use model_catalog::{catalog, config::digest, fetch, reader::Reader};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    thread,
};
use tempfile::tempdir;

fn serve(responses: Vec<(&'static str, u16, Vec<u8>)>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        for (path, status, bytes) in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let mut input = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            input.read_line(&mut request).unwrap();
            assert_eq!(request.split_whitespace().nth(1), Some(path));
            loop {
                let mut header = String::new();
                input.read_line(&mut header).unwrap();
                if header.trim().is_empty() {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 {status} response\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )
            .unwrap();
            stream.write_all(&bytes).unwrap();
        }
    });
    (format!("http://{addr}"), handle)
}

fn registry(base: &str, profile: Value) -> Value {
    json!({"sources":{"fixture":{"publisher":"Test author","host":"local","entry":base,"scope":"Fixed test input","access":"local HTTP","retention":"local_original_factual_export"}},
        "targets":[{"id":"sample","source":"fixture","url":format!("{base}/sample"),"profile":"fixture","required":true}],
        "profiles":{"fixture":profile},"fields":{},"terms":{}})
}
fn field(kind: &str) -> Value {
    json!({"kind":kind,"scope":"Fixture contract","basis":"Independent acceptance case","definition":"Fixture property"})
}
fn write_config(dir: &Path, name: &str, config: &Value) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, serde_json::to_vec(config).unwrap()).unwrap();
    path
}
fn db(path: &Path) -> Connection {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

fn open_frozen_reader(path: &Path) -> anyhow::Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let versions = db
        .prepare("SELECT format_major FROM catalog_meta")?
        .query_map([], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    anyhow::ensure!(versions == [1], "unsupported first-reader format");
    Ok(db)
}

#[test]
fn both_readers_read_both_catalogs_and_preserve_originals() {
    let cases: Vec<_> = include_str!("fixtures/compatibility.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let cols: Vec<_> = line.split('\t').collect();
            assert_eq!(cols.len(), 5);
            let mut body: Value = serde_json::from_str(cols[1]).unwrap();
            body["id"] = cols[0].into();
            (
                cols[0],
                body,
                cols[2],
                serde_json::from_str::<Value>(cols[3]).unwrap(),
                serde_json::from_str::<Value>(cols[4]).unwrap(),
            )
        })
        .collect();
    let body = serde_json::to_vec(&cases.iter().map(|c| &c.1).collect::<Vec<_>>()).unwrap();
    let (base, server) = serve(vec![("/sample", 200, body.clone())]);
    let dir = tempdir().unwrap();
    let root = dir.path();
    let batch = root.join("batch");
    let mut config = registry(
        &base,
        json!({"layout":"list","id_path":"/id","namespace":"model:test","subject_kind":"model","rules":[]}),
    );
    for (name, kind) in [
        ("display_name", "text"),
        ("primary_input", "term"),
        ("input_modality", "set"),
        ("complete_band_sequence", "sequence"),
        ("native_context_tokens", "integer"),
        ("example_enabled", "boolean"),
    ] {
        config["fields"][name] = field(kind);
    }
    config["fields"]["native_context_tokens"]["unit"] = "token".into();
    config["terms"] =
        json!({"modality":{"audio":"audio","text":"text"},"bands":{"B02":"blue","B04":"red"}});
    for name in ["primary_input", "input_modality"] {
        config["fields"][name]["scheme"] = "modality".into();
    }
    config["fields"]["complete_band_sequence"]["scheme"] = "bands".into();
    config["profiles"]["fixture"]["rules"] = json!([
        {"path":"/label/name","field":"display_name"},
        {"path":"/primary_input","field":"primary_input","aliases":{"text":"text","audio":"audio"}},
        {"path":"/inputs","field":"input_modality","aliases":{"text":"text","audio":"audio"},"exhaustive_path":"/exhaustive"},
        {"path":"/bands","field":"complete_band_sequence","aliases":{"B02":"B02","B04":"B04"}},
        {"path":"/context","field":"native_context_tokens","quantity":true},
        {"path":"/settings/enabled","field":"example_enabled","default":true,"default_basis":"Fixture specification: omitted enabled in an observed settings object means true."}
    ]);
    let first = write_config(root, "first.json", &config);
    fetch::collect(&first, &batch).unwrap();
    server.join().unwrap();
    let initial = root.join("first.sqlite");
    catalog::build(&batch, &initial, None).unwrap();
    config["fields"]["display_tone"] = field("text");
    config["terms"]["modality"]["example_signal"] = json!({"label":"Example signal","definition":"Signal introduced in the second fixture vocabulary."});
    let rules = config["profiles"]["fixture"]["rules"]
        .as_array_mut()
        .unwrap();
    for r in &mut *rules {
        if r["field"] == "input_modality" || r["field"] == "primary_input" {
            r["aliases"]["vendor_signal"] = "example_signal".into();
        }
    }
    rules.push(json!({"path":"/label/tone","field":"display_tone"}));
    let second = write_config(root, "second.json", &config);
    let next = root.join("next.sqlite");
    catalog::build(&batch, &next, Some(&second)).unwrap();
    // A later file may additionally expose a typed column for frequently used values.
    Connection::open(&next).unwrap().execute_batch("ALTER TABLE subject ADD COLUMN display_tone TEXT; UPDATE subject SET display_tone=(SELECT value FROM model_field f WHERE f.subject_id=subject.subject_id AND f.field_code='display_tone'); INSERT INTO column_doc VALUES('subject','display_tone','Optional tone label.','Not supplied.');").unwrap();
    catalog::verify(&next).unwrap();
    let known = ["text", "audio", "example_signal", "B02", "B04"];
    for (edition, file) in [(1, &initial), (2, &next)] {
        let sql = open_frozen_reader(file).unwrap();
        let reader = Reader::open(file).unwrap();
        let hash: String = sql
            .query_row(
                "SELECT sha256 FROM observation WHERE target_id='sample'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hash, digest(&body));
        assert_eq!(fetch::object(&batch, &hash).unwrap(), body);
        for (id, _, probe, old, upgraded) in &cases {
            let subject = format!("model:test/{id}");
            let term = probe.strip_prefix("supports_");
            let code = if term.is_some() {
                "input_modality"
            } else {
                probe
            };
            let frozen: Option<String> = sql
                .query_row(
                    include_str!("fixtures/reader_v1.sql"),
                    params![subject, code, term],
                    |r| r.get(0),
                )
                .optional()
                .unwrap()
                .flatten();
            let legacy = frozen
                .map(|s| serde_json::from_str::<Value>(&s).unwrap())
                .unwrap_or(Value::Null);
            assert_eq!(&legacy, old, "legacy reader, file {edition}, {id}");
            let current = if let Some(code) = term {
                json!(
                    reader
                        .supports(&subject, "input_modality", "", code, &known)
                        .unwrap()
                )
            } else if *probe == "display_tone" {
                if reader.has_column("subject", "display_tone").unwrap() {
                    json!(
                        sql.query_row(
                            "SELECT display_tone FROM subject WHERE subject_id=?1",
                            [&subject],
                            |r| r.get::<_, Option<String>>(0)
                        )
                        .unwrap()
                    )
                } else {
                    Value::Null
                }
            } else {
                reader
                    .value(&subject, probe, "", &known)
                    .unwrap()
                    .map_or(Value::Null, |v| {
                        if *probe == "example_enabled" {
                            json!({"value":v.value,"origin":v.origin})
                        } else {
                            v.value
                        }
                    })
            };
            assert_eq!(
                &current,
                if edition == 1 { old } else { upgraded },
                "current reader, file {edition}, {id}"
            );
        }
    }
    let future = root.join("major2.sqlite");
    Connection::open(&future)
        .unwrap()
        .execute_batch(
            "CREATE TABLE catalog_meta(format_major INTEGER); INSERT INTO catalog_meta VALUES (2);",
        )
        .unwrap();
    assert!(
        open_frozen_reader(&future)
            .err()
            .unwrap()
            .to_string()
            .contains("unsupported")
    );
    assert!(
        Reader::open(&future)
            .err()
            .unwrap()
            .to_string()
            .contains("unsupported catalog format")
    );
}

#[test]
fn interrupted_capture_and_failed_rebuild_leave_previous_delivery_readable() {
    let payload = br#"[{"id":"M","count":5}]"#.to_vec();
    let (base, server) = serve(vec![
        ("/sample", 200, payload.clone()),
        ("/other", 503, vec![]),
        ("/optional", 401, vec![]),
        ("/other", 200, b"[]".to_vec()),
        ("/optional", 401, vec![]),
    ]);
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut reg = registry(
        &base,
        json!({"layout":"list","id_path":"/id","namespace":"model:test","subject_kind":"model","rules":[{"path":"/count","field":"count"}]}),
    );
    reg["fields"]["count"] = field("integer");
    for (id, required, enabled) in [
        ("other", true, true),
        ("optional", false, true),
        ("planned", false, false),
    ] {
        reg["targets"].as_array_mut().unwrap().push(json!({"id":id,"source":"fixture","url":format!("{base}/{id}"),"profile":"fixture","required":required,"enabled":enabled}));
    }
    let spec = write_config(root, "registry.json", &reg);
    let batch = root.join("capture");
    let output = root.join("catalog.sqlite");
    assert!(
        fetch::collect(&spec, &batch)
            .unwrap_err()
            .to_string()
            .contains("required")
    );
    assert!(catalog::build(&batch, &output, None).is_err());
    assert!(!output.exists());
    let before = fetch::Batch::load(&batch)
        .unwrap()
        .0
        .observations
        .remove("sample")
        .unwrap();
    fetch::collect(&spec, &batch).unwrap();
    server.join().unwrap();
    let after = fetch::Batch::load(&batch).unwrap().0.observations;
    assert_eq!(after["sample"].fetched_at, before.fetched_at);
    assert_eq!(after["other"].status, "empty");
    assert_eq!(after["optional"].http_status, Some(401));
    assert_eq!(after["planned"].status, "unrequested");
    catalog::build(&batch, &output, None).unwrap();
    let original = fs::read(&output).unwrap();
    catalog::build(&batch, &output, None).unwrap();
    assert_eq!(fs::read(&output).unwrap(), original);
    fs::write(
        batch.join("objects").join(digest(&payload)),
        b"tampered body",
    )
    .unwrap();
    assert!(
        catalog::build(&batch, &output, None)
            .unwrap_err()
            .to_string()
            .contains("checksum")
    );
    assert_eq!(fs::read(&output).unwrap(), original);
    catalog::verify(&output).unwrap();
    let broken = root.join("missing-view.sqlite");
    fs::copy(&output, &broken).unwrap();
    Connection::open(&broken)
        .unwrap()
        .execute_batch(
            "DROP VIEW model_field;
         DELETE FROM column_doc WHERE table_name='model_field';
         DELETE FROM table_doc WHERE table_name='model_field';",
        )
        .unwrap();
    assert!(
        catalog::verify(&broken)
            .unwrap_err()
            .to_string()
            .contains("required catalog views")
    );
}

#[test]
fn reviewed_anchors_detect_swapped_values_and_keep_the_decision_history() {
    let html = "<html><table><tr><th rowspan='2'>Model</th><th colspan='2'>Specifications</th></tr><tr><th>Layers</th><th>Heads</th></tr><tr><td>A</td><td>36</td><td>8</td></tr><tr><td>B</td><td>40</td><td>10</td></tr></table><p>A reaches 100 tokens. B is mentioned for comparison.</p></html>";
    let swapped = html
        .replace(">36<", ">staging<")
        .replace(">40<", ">36<")
        .replace(">staging<", ">40<");
    let (base, server) = serve(vec![
        ("/sample", 200, html.as_bytes().to_vec()),
        ("/sample", 200, swapped.into_bytes()),
        (
            "/sample",
            200,
            b"<html><body>Loading...</body></html>".to_vec(),
        ),
    ]);
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut reg = registry(&base, json!({"layout":"html"}));
    for s in ["A", "B"] {
        reg["subjects"][s] = json!({"kind":"model","label":s});
    }
    for f in ["layers", "context"] {
        reg["fields"][f] = field("integer");
    }
    reg["documents"]["sample"] = json!([
        {"form":"table","row_header":"Model","column":"Layers","rows":{"A":"A","B":"B"},"field":"layers"},
        {"form":"passage","anchors":["A reaches","for comparison"],"pattern":"([0-9]+) tokens","field":"context",
         "bindings":[{"subject":"A","role":"subject","status":"candidate","anchor":"A reaches","reason":"Initial candidate"},
                     {"subject":"B","role":"mention","status":"confirmed","anchor":"B is mentioned","reason":"Comparison clause"}]}
    ]);
    reg["checks"] = json!([{"target":"sample","field":"layers","subject":"A","value":36},{"target":"sample","field":"layers","subject":"B","value":36,"forbidden":true}]);
    let spec = write_config(root, "original.json", &reg);
    let first = root.join("first");
    let second = root.join("second");
    let shell = root.join("shell");
    let output = root.join("catalog.sqlite");
    fetch::collect(&spec, &first).unwrap();
    catalog::build(&first, &output, None).unwrap();
    assert!(
        Reader::open(&output)
            .unwrap()
            .value("A", "context", "", &[])
            .unwrap()
            .is_none()
    );
    let conn = db(&output);
    let locator: String = conn
        .query_row(
            "SELECT locator FROM statement WHERE field_code='context'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    drop(conn);
    reg["reviews"] = json!([{"target":"sample","sha256":digest(html.as_bytes()),"locator":locator,"field":"context",
        "decisions":[{"subject":"B","role":"subject","status":"candidate","anchor":"p[1]","reason":"Candidate before comparison review"},
                     {"subject":"B","role":"subject","status":"rejected","anchor":"p[1]","reason":"B is in the comparison clause"},
                     {"subject":"A","role":"subject","status":"confirmed","anchor":"p[1]","reason":"A is the grammatical subject"}]}]);
    let revised = write_config(root, "reviewed.json", &reg);
    catalog::build(&first, &output, Some(&revised)).unwrap();
    assert_eq!(
        Reader::open(&output)
            .unwrap()
            .value("A", "context", "", &[])
            .unwrap()
            .unwrap()
            .value,
        json!(100)
    );
    assert!(
        Reader::open(&output)
            .unwrap()
            .value("B", "context", "", &[])
            .unwrap()
            .is_none()
    );
    let conn = db(&output);
    let states:Vec<String>=conn.prepare("SELECT status FROM binding WHERE role='subject' AND subject_id='B' AND statement_id=(SELECT statement_id FROM statement WHERE field_code='context') ORDER BY binding_id").unwrap().query_map([],|r|r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
    assert_eq!(states, ["candidate", "rejected"]);
    drop(conn);
    let committed = fs::read(&output).unwrap();
    fetch::collect(&spec, &second).unwrap();
    assert!(
        catalog::build(&second, &output, Some(&revised))
            .unwrap_err()
            .to_string()
            .contains("attribution check")
    );
    assert_eq!(fs::read(&output).unwrap(), committed);
    assert!(fetch::collect(&spec, &shell).is_err());
    server.join().unwrap();
    assert_eq!(
        fetch::Batch::load(&shell).unwrap().0.observations["sample"].status,
        "invalid"
    );
}

#[test]
fn new_qualifiers_isolate_the_affected_json_claim_and_reviews_apply_to_json() {
    let bytes = br#"[
        {"id":17,"limit":{"value":125,"applies_when":"extension"},"label":"M"},
        {"id":18,"limit":{"value":64},"label":"N"},
        {"id":19,"label":[{"unrelated":"local only"}]}
    ]"#
    .to_vec();
    let (base, srv) = serve(vec![("/sample", 200, bytes.clone())]);
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut reg = registry(
        &base,
        json!({"layout":"list","id_path":"/id","namespace":"model:test","subject_kind":"model","rules":[{"path":"/limit/value","field":"limit","protected_parent_keys":["value"]},{"path":"/label","field":"label"}]}),
    );
    reg["fields"]["limit"] = field("integer");
    reg["fields"]["label"] = field("text");
    reg["subjects"] = json!({"model:test/18":{"kind":"model","label":"N"},"model:test/other":{"kind":"model","label":"Corrected owner of just this attribute"}});
    reg["reviews"] = json!([{"target":"sample","sha256":digest(&bytes),"locator":"/1/label","field":"label",
        "decisions":[{"subject":"model:test/18","role":"subject","status":"rejected","anchor":"/1/label","reason":"Reviewed exception to object-wide attribution"},
                     {"subject":"model:test/other","role":"subject","status":"confirmed","anchor":"/1/label","reason":"Reviewed source attribute"}]}]);
    let cfg = write_config(root, "test.json", &reg);
    let batch = root.join("batch");
    let file = root.join("catalog.sqlite");
    fetch::collect(&cfg, &batch).unwrap();
    srv.join().unwrap();
    catalog::build(&batch, &file, None).unwrap();
    let r = Reader::open(&file).unwrap();
    let unexpected: (String, Option<String>) = db(&file)
        .query_row(
            "SELECT state, raw_json FROM statement WHERE locator='/2/label'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(unexpected, ("invalid".into(), None));
    assert_eq!(fetch::object(&batch, &digest(&bytes)).unwrap(), bytes);
    assert!(
        r.value("model:test/17", "limit", "", &[])
            .unwrap()
            .is_none()
    );
    assert_eq!(
        r.value("model:test/17", "label", "", &[])
            .unwrap()
            .unwrap()
            .value,
        json!("M")
    );
    assert_eq!(
        r.value("model:test/18", "limit", "", &[])
            .unwrap()
            .unwrap()
            .value,
        json!(64)
    );
    assert!(
        r.value("model:test/18", "label", "", &[])
            .unwrap()
            .is_none()
    );
    assert_eq!(
        r.value("model:test/other", "label", "", &[])
            .unwrap()
            .unwrap()
            .value,
        json!("N")
    );
}

#[test]
fn an_updated_profile_can_recover_a_stored_response_without_refetching() {
    let raw = br#"{"new":[{"id":"M","n":1},{"id":"M","n":1.0},{"id":"N","n":2},{"id":"N","n":4}]}"#;
    let (base, server) = serve(vec![("/sample", 200, raw.to_vec())]);
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let batch = root.join("capture");
    let output = root.join("catalog.sqlite");
    let mut reg = registry(
        &base,
        json!({"layout":"list","root":"/old","id_path":"/id","namespace":"model:test","subject_kind":"model","rules":[{"path":"/n","field":"threshold"}]}),
    );
    reg["fields"]["threshold"] = field("number");
    let old = write_config(root, "old.json", &reg);
    assert!(fetch::collect(&old, &batch).is_err());
    server.join().unwrap();
    assert!(catalog::build(&batch, &output, None).is_err());
    reg["profiles"]["fixture"]["root"] = "/new".into();
    let new = write_config(root, "new.json", &reg);
    catalog::build(&batch, &output, Some(&new)).unwrap();
    let sql = db(&output);
    let statuses: (String, String, i32) = sql
        .query_row(
            "SELECT capture_status,status,record_count FROM observation",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(statuses, ("invalid".into(), "ok".into(), 4));
    let states: Vec<(String, Option<i64>)> = sql
        .prepare("SELECT state,value FROM model_field ORDER BY subject_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(
        states,
        vec![("known".into(), Some(1)), ("conflict".into(), None)]
    );
}
