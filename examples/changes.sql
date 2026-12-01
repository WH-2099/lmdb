-- Run on the current catalog with the earlier catalog attached as "previous".
CREATE TEMP VIEW IF NOT EXISTS comparable_targets AS
SELECT n.target_id, n.record_count AS current_records, p.record_count AS previous_records
FROM main.observation AS n
JOIN previous.observation AS p USING (target_id, source_id, profile, requested_url)
WHERE n.status IN ('ok', 'empty') AND p.status IN ('ok', 'empty');

-- A first-seen path and a new shape on an existing path warrant different reviews.
SELECT f.target_id, f.path, f.json_kind,
       CASE WHEN EXISTS (
           SELECT 1 FROM previous.field_inventory AS p
           WHERE p.target_id = f.target_id AND p.path = f.path
       ) THEN 'new_type' ELSE 'new_path' END AS change,
       f.records AS records_with_shape, c.current_records, c.previous_records, f.example_locator
FROM main.field_inventory AS f JOIN comparable_targets AS c USING (target_id)
WHERE NOT EXISTS (
    SELECT 1 FROM previous.field_inventory AS p
    WHERE p.target_id = f.target_id AND p.path = f.path AND p.json_kind = f.json_kind
)
ORDER BY f.target_id, f.path, f.json_kind;

-- Compare source spellings, including values that have since been given a canonical code.
WITH current_labels AS (
    SELECT DISTINCT f.target_id, substr(s.locator, length(f.locator) + 1) AS source_path,
           s.field_code, j.atom AS raw_label
    FROM main.statement AS s JOIN main.fragment AS f USING (fragment_id)
    JOIN main.field_def AS d USING (field_code) JOIN json_each(s.raw_json) AS j
    JOIN comparable_targets AS c USING (target_id)
    WHERE d.kind IN ('term', 'set', 'sequence') AND j.type = 'text'
), previous_labels AS (
    SELECT DISTINCT f.target_id, substr(s.locator, length(f.locator) + 1) AS source_path,
           s.field_code, j.atom AS raw_label
    FROM previous.statement AS s JOIN previous.fragment AS f USING (fragment_id)
    JOIN previous.field_def AS d USING (field_code) JOIN json_each(s.raw_json) AS j
    JOIN comparable_targets AS c USING (target_id)
    WHERE d.kind IN ('term', 'set', 'sequence') AND j.type = 'text'
)
SELECT target_id, source_path, field_code, raw_label FROM current_labels
EXCEPT SELECT target_id, source_path, field_code, raw_label FROM previous_labels
ORDER BY target_id, source_path, field_code, raw_label;
