-- Retrieve the native and extended limits with their individual source locations.
SELECT e.field_code, e.value_json, e.condition, o.source_id, o.requested_url,
       e.locator, e.anchor, o.fetched_at, o.sha256
FROM model_field_evidence AS e
JOIN observation AS o USING (target_id)
WHERE e.subject_id = 'model:hf/Qwen/Qwen3-8B'
  AND e.field_code IN ('native_context_tokens', 'extended_context_tokens')
  AND e.state = 'known'
ORDER BY e.field_code, o.source_id;

-- Follow one release passage back to the models it describes or compares.
SELECT f.locator AS passage, s.field_code, b.subject_id, b.role, b.status, b.anchor
FROM fragment AS f
JOIN statement AS s USING (fragment_id)
JOIN current_binding AS b USING (statement_id)
WHERE f.target_id = 'openai-launch' AND s.field_code = 'launch_context_tokens'
ORDER BY b.role, b.subject_id;

-- Look up a property, its controlled terms and the source paths approved for it.
SELECT d.field_code, d.definition, a.source_id, a.path, a.raw_label, t.code, t.label, t.definition
FROM field_def AS d
JOIN term_alias AS a USING (field_code)
JOIN term AS t ON t.scheme = a.scheme AND t.code = a.code
WHERE d.field_code = 'input_modality' AND t.code = 'pdf'
ORDER BY a.source_id;

-- Review remaining vocabulary gaps before expanding a mapping.
SELECT o.source_id, s.field_code, u.raw_label, count(*) AS occurrences
FROM unmapped_term AS u
JOIN statement AS s USING (statement_id)
JOIN fragment AS f USING (fragment_id)
JOIN observation AS o USING (target_id)
GROUP BY o.source_id, s.field_code, u.raw_label
ORDER BY occurrences DESC, o.source_id, s.field_code;
