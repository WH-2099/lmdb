PRAGMA foreign_keys = ON;

CREATE TABLE catalog_meta ( -- Format and inputs used to construct this file.
    format_major INTEGER PRIMARY KEY CHECK (format_major = 1), -- Public SQLite contract supported by the reader.
    dictionary_revision TEXT NOT NULL, -- SHA-256 of the registry used to interpret the batch.
    capture_revision TEXT NOT NULL, -- SHA-256 of the registry used to request the materials.
    batch_digest TEXT NOT NULL, -- SHA-256 of the ordered capture manifest.
    observed_from TEXT, -- Earliest request time in UTC. | No request was made.
    observed_until TEXT -- Latest request time in UTC. | No request was made.
) STRICT;

CREATE TABLE source ( -- Registered publishers and access routes.
    source_id TEXT PRIMARY KEY, -- Stable source key.
    publisher TEXT NOT NULL, -- Organization responsible for the material or catalog.
    host TEXT NOT NULL, -- Platform serving the material.
    entry TEXT NOT NULL, -- Discovery or documentation URL.
    scope TEXT NOT NULL, -- Population sampled by this source.
    access TEXT NOT NULL, -- Access prerequisites.
    retention TEXT NOT NULL -- Local original and downstream redistribution policy.
) STRICT;

CREATE TABLE observation ( -- One planned retrieval, including skipped and failed requests.
    target_id TEXT PRIMARY KEY, -- Stable request key within the batch.
    source_id TEXT NOT NULL REFERENCES source, -- Registered source.
    profile TEXT NOT NULL, -- Interpretation rules selected for the response.
    requested_url TEXT NOT NULL, -- Requested URL including sampling or revision parameters.
    required INTEGER NOT NULL CHECK (required IN (0,1)), -- Whether a failed retrieval blocks handoff.
    revision TEXT, -- Upstream revision requested. | Moving resource or no upstream revision.
    capture_status TEXT NOT NULL, -- Outcome recorded by the original capture.
    status TEXT NOT NULL, -- Outcome such as ok, empty, invalid, http_error or unrequested.
    fetched_at TEXT, -- UTC time of the request. | Request not attempted.
    final_url TEXT, -- URL after redirects. | No HTTP response.
    http_status INTEGER, -- HTTP status code. | No HTTP response.
    sha256 TEXT, -- Digest of the local original. | No retained response body.
    record_count INTEGER, -- Validated objects or reviewed document fragments. | No interpretable body.
    detail TEXT -- Diagnostic explaining a gap. | No diagnostic.
) STRICT;

CREATE TABLE subject ( -- Distinct models, artifacts, services and families.
    subject_id TEXT PRIMARY KEY, -- Stable catalog identity including its namespace.
    kind TEXT NOT NULL CHECK (kind IN ('model','service','artifact','family')), -- Entity type.
    label TEXT NOT NULL -- Readable name or native identifier.
) STRICT;

CREATE TABLE external_id ( -- Provider identities actually observed in a record.
    namespace TEXT NOT NULL, -- Provider and object namespace.
    native_id TEXT NOT NULL, -- Exact external identifier.
    subject_id TEXT NOT NULL REFERENCES subject, -- Catalog subject.
    PRIMARY KEY (namespace,native_id)
) STRICT;

CREATE TABLE field_def ( -- Meaning of each normalized property.
    field_code TEXT PRIMARY KEY, -- Stable field code.
    kind TEXT NOT NULL, -- Normalized scalar or collection kind.
    scheme TEXT, -- Controlled vocabulary. | Field has no controlled vocabulary.
    unit TEXT, -- Canonical unit. | Unitless property.
    definition TEXT NOT NULL, -- Question answered by this field.
    scope TEXT NOT NULL, -- Subjects and circumstances where the field applies.
    basis TEXT NOT NULL, -- Evidence or distinction that justifies the definition.
    UNIQUE (field_code,scheme)
) STRICT;

CREATE TABLE term ( -- Defined terms in open domain vocabularies.
    scheme TEXT NOT NULL, -- Vocabulary identifier.
    code TEXT NOT NULL, -- Stable term code in this vocabulary.
    definition TEXT NOT NULL, -- Explanation of the term.
    label TEXT NOT NULL, -- Display name independent of the stable code.
    PRIMARY KEY (scheme,code)
) STRICT;

CREATE TABLE source_field_map ( -- Reviewed mappings scoped by source, representation and path.
    source_id TEXT NOT NULL REFERENCES source, -- Source for which this mapping applies.
    profile TEXT NOT NULL, -- Representation and extraction rules.
    path TEXT NOT NULL, -- Source field pointer relative to its object.
    field_code TEXT NOT NULL REFERENCES field_def, -- Normalized meaning of this path.
    default_json TEXT, -- Value derived when the key is absent in an observed parent. | No registered source default.
    default_basis TEXT, -- Source contract supporting derivation. | No registered source default.
    protected_parent_keys_json TEXT, -- Reviewed sibling keys that may qualify the value. | This rule reads an independent property.
    CHECK ((default_json IS NULL) = (default_basis IS NULL)),
    PRIMARY KEY (source_id,profile,path,field_code)
) STRICT;

CREATE TABLE term_alias ( -- Approved equivalents for one source path.
    source_id TEXT NOT NULL, -- Source for which this alias was reviewed.
    profile TEXT NOT NULL, -- Representation and extraction rules.
    path TEXT NOT NULL, -- Original field pointer.
    field_code TEXT NOT NULL, -- Normalized field.
    raw_label TEXT NOT NULL, -- Exact upstream label.
    scheme TEXT NOT NULL, -- Vocabulary of the normalized field.
    code TEXT NOT NULL, -- Confirmed equivalent term.
    PRIMARY KEY (source_id,profile,path,field_code,raw_label),
    FOREIGN KEY (source_id,profile,path,field_code) REFERENCES source_field_map,
    FOREIGN KEY (field_code,scheme) REFERENCES field_def(field_code,scheme),
    FOREIGN KEY (scheme,code) REFERENCES term
) STRICT;

CREATE TABLE fragment ( -- Source object, table row or passage in a captured response.
    fragment_id INTEGER PRIMARY KEY, -- File-local evidence identifier.
    target_id TEXT NOT NULL REFERENCES observation, -- Acquisition containing the fragment.
    locator TEXT NOT NULL, -- JSON Pointer or document location within the original.
    native_name TEXT, -- Subject label found at this location. | No subject label available.
    UNIQUE (target_id,locator)
) STRICT;

CREATE TABLE statement ( -- One field observation including unresolved and missing values.
    statement_id INTEGER PRIMARY KEY, -- File-local statement identifier.
    fragment_id INTEGER NOT NULL REFERENCES fragment, -- Enclosing source fragment.
    field_code TEXT NOT NULL REFERENCES field_def, -- Reviewed interpretation attempted.
    locator TEXT NOT NULL, -- Location of the value in the captured material.
    raw_form TEXT NOT NULL, -- JSON kind or missing, including explicit null and empty arrays.
    raw_json TEXT CHECK (raw_json IS NULL OR json_valid(raw_json)), -- Selected factual source value. | Absent or only retained with the source original.
    state TEXT NOT NULL CHECK (state IN ('known','default','partial','unmapped','missing','null','invalid')), -- Result of interpreting this field.
    value_json TEXT CHECK (value_json IS NULL OR json_valid(value_json)), -- Complete normalized value encoded as JSON. | No complete normalized value.
    condition TEXT NOT NULL, -- Applicability condition, empty for an unconditional statement.
    source_exhaustive INTEGER CHECK (source_exhaustive IN (0,1)), -- Whether the source enumerates all members. | Not declared or not a collection.
    mapping_complete INTEGER NOT NULL CHECK (mapping_complete IN (0,1)), -- Whether every observed component was interpreted.
    UNIQUE (statement_id,field_code)
) STRICT;

CREATE TABLE binding ( -- Reviewed subject and mention decisions, retained in decision order.
    binding_id INTEGER PRIMARY KEY, -- Order in which decisions were applied.
    statement_id INTEGER NOT NULL REFERENCES statement, -- Statement being attributed.
    subject_id TEXT NOT NULL REFERENCES subject, -- Candidate or mentioned entity.
    role TEXT NOT NULL CHECK (role IN ('subject','mention')), -- Subject of the claim or incidental mention.
    status TEXT NOT NULL CHECK (status IN ('confirmed','candidate','rejected')), -- Review decision.
    anchor TEXT NOT NULL, -- Source pointer, row header or text identifying the entity.
    reason TEXT NOT NULL -- Why this decision applies.
) STRICT;
CREATE INDEX binding_lookup ON binding(statement_id,subject_id,role,binding_id);

CREATE TABLE review_scope ( -- Application of manual corrections to an exact captured original.
    target_id TEXT NOT NULL REFERENCES observation, -- Reviewed source target.
    sha256 TEXT NOT NULL, -- Exact original to which the decisions apply.
    locator TEXT NOT NULL, -- Reviewed value location.
    field_code TEXT NOT NULL REFERENCES field_def, -- Reviewed property.
    applied INTEGER NOT NULL CHECK (applied IN (0,1)), -- One when the captured observation matches the reviewed original.
    PRIMARY KEY (target_id,sha256,locator,field_code)
) STRICT;

CREATE TABLE member ( -- Recognized members with original positions.
    statement_id INTEGER NOT NULL, -- Collection or term statement.
    field_code TEXT NOT NULL, -- Normalized property.
    position INTEGER NOT NULL, -- Zero-based position in the source.
    scheme TEXT NOT NULL, -- Vocabulary of the field.
    code TEXT NOT NULL, -- Recognized term.
    PRIMARY KEY (statement_id,position),
    FOREIGN KEY (statement_id,field_code) REFERENCES statement(statement_id,field_code),
    FOREIGN KEY (field_code,scheme) REFERENCES field_def(field_code,scheme),
    FOREIGN KEY (scheme,code) REFERENCES term
) STRICT;

CREATE TABLE unmapped_term ( -- Short unknown raw labels available for vocabulary review.
    statement_id INTEGER NOT NULL REFERENCES statement, -- Affected observation.
    position INTEGER NOT NULL, -- Position in source order.
    raw_label TEXT, -- Unmapped source term. | Malformed member or retained only in original.
    PRIMARY KEY (statement_id,position)
) STRICT;

CREATE TABLE subject_reference ( -- Directed references such as a base model or a weight shard.
    fragment_id INTEGER NOT NULL REFERENCES fragment, -- Evidence from the source object.
    subject_id TEXT NOT NULL REFERENCES subject, -- Entity making the reference.
    relation TEXT NOT NULL, -- Reviewed relationship kind.
    related_id TEXT NOT NULL REFERENCES subject, -- Entity referenced.
    locator TEXT NOT NULL, -- First pointer witnessing this relation in the object.
    PRIMARY KEY (fragment_id,subject_id,relation,related_id)
) STRICT;

CREATE TABLE field_inventory ( -- Observed paths and JSON shapes within the declared sample.
    target_id TEXT NOT NULL REFERENCES observation, -- Sampled target.
    path TEXT NOT NULL, -- Relative path with wildcard array positions.
    json_kind TEXT NOT NULL, -- Observed JSON shape at this path.
    records INTEGER NOT NULL, -- Source objects exhibiting this path and shape.
    occurrences INTEGER NOT NULL, -- Total instances including repeated array members.
    example_locator TEXT NOT NULL, -- First concrete source pointer for inspection.
    PRIMARY KEY (target_id,path,json_kind)
) STRICT;

CREATE TABLE table_doc ( -- Descriptions for public tables and views.
    table_name TEXT PRIMARY KEY, -- Name in sqlite_schema.
    description TEXT NOT NULL -- Purpose of the public relation.
) STRICT;

CREATE TABLE column_doc ( -- Persistent descriptions and NULL meanings for public columns.
    table_name TEXT NOT NULL REFERENCES table_doc, -- Public relation containing this column.
    column_name TEXT NOT NULL, -- Public column name.
    description TEXT NOT NULL, -- Meaning of this column.
    null_meaning TEXT, -- Meaning of SQL NULL. | Column has no documented NULL case.
    PRIMARY KEY (table_name,column_name)
) STRICT;

CREATE VIEW current_binding ( -- Latest review for each statement, entity and role.
    statement_id, -- Statement under review.
    subject_id, -- Reviewed entity.
    role, -- Subject or mention.
    status, -- Latest review outcome.
    anchor, -- Latest supporting subject locator.
    reason -- Latest review rationale.
) AS SELECT b.statement_id,b.subject_id,b.role,b.status,b.anchor,b.reason FROM binding b
WHERE NOT EXISTS (SELECT 1 FROM binding n WHERE n.statement_id=b.statement_id AND n.subject_id=b.subject_id AND n.role=b.role AND n.binding_id>b.binding_id);

CREATE VIEW model_field_evidence ( -- Confirmed subject bindings and their evidence, including unknown values.
    subject_id, -- Confirmed owner of this claim.
    field_code, -- Normalized property.
    statement_id, -- File-local evidence identifier.
    state, -- Field interpretation result.
    value_json, -- Complete normalized JSON value. | No complete normalized value.
    condition, -- Applicability condition.
    target_id, -- Source observation.
    locator, -- Value location in the original.
    anchor -- Location identifying the subject.
) AS SELECT b.subject_id,s.field_code,s.statement_id,s.state,s.value_json,s.condition,f.target_id,s.locator,b.anchor
FROM current_binding b JOIN statement s USING(statement_id) JOIN fragment f USING(fragment_id)
WHERE b.role='subject' AND b.status='confirmed';

CREATE VIEW model_field ( -- Readable scalar values with disagreement exposed.
    subject_id, -- Confirmed owner.
    field_code, -- Stable property code.
    condition, -- Applicability condition.
    state, -- Known or conflict.
    value -- SQLite typed scalar. | Evidence conflicts.
) AS SELECT e.subject_id,e.field_code,e.condition,
    CASE WHEN count(DISTINCT e.value_json)=1 THEN 'known' ELSE 'conflict' END,
    CASE WHEN count(DISTINCT e.value_json)=1 THEN json_extract(min(e.value_json),'$') END
FROM model_field_evidence e JOIN field_def d USING(field_code)
WHERE e.state IN ('known','default') AND d.kind NOT IN ('set','sequence')
GROUP BY e.subject_id,e.field_code,e.condition;
