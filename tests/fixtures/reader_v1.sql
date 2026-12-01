-- The first consumer's named-column query for one confirmed, unconditional fixture claim.
WITH claim AS (
    SELECT s.statement_id, s.value_json, s.state, s.source_exhaustive, s.mapping_complete
    FROM model_field_evidence e JOIN statement s USING (statement_id)
    WHERE e.subject_id = ?1 AND e.field_code = ?2 AND e.condition = ''
), members AS (
    SELECT m.code FROM member m JOIN claim c USING (statement_id)
)
SELECT CASE
    WHEN ?2 = 'input_modality' THEN
        CASE WHEN ?3 NOT IN ('text','audio') THEN NULL
             WHEN EXISTS (SELECT 1 FROM members WHERE code = ?3) THEN 'true'
             WHEN c.source_exhaustive = 1 AND c.mapping_complete = 1
                  AND NOT EXISTS (SELECT 1 FROM members WHERE code NOT IN ('text','audio')) THEN 'false'
        END
    WHEN c.state NOT IN ('known','default') THEN NULL
    WHEN ?2 = 'example_enabled' THEN json_object('value',json(c.value_json),'origin',CASE c.state WHEN 'default' THEN 'default' ELSE 'source' END)
    WHEN ?2 = 'primary_input' AND json_extract(c.value_json,'$') IN ('text','audio') THEN c.value_json
    WHEN ?2 = 'complete_band_sequence' AND NOT EXISTS (SELECT 1 FROM members WHERE code NOT IN ('B02','B04')) THEN c.value_json
    WHEN ?2 IN ('display_name','native_context_tokens') THEN c.value_json
END FROM claim c;
