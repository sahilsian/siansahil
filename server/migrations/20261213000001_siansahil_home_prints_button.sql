-- siansahil.com: the home page intro's main button goes to the Prints page instead of the
-- Gallery. (Button destinations can't be changed from the dashboard, only their words.)
UPDATE documents
SET data = jsonb_set(
        data,
        '{blocks}',
        (
            SELECT jsonb_agg(
                       CASE
                           WHEN block ->> 'type' = 'hero' AND block -> 'primary' ->> 'to' = '/products'
                               THEN jsonb_set(block, '{primary}', jsonb_build_object('label', 'Prints', 'variant', 'primary', 'to', '/prints'))
                           ELSE block
                       END
                       ORDER BY position
                   )
            FROM jsonb_array_elements(data -> 'blocks') WITH ORDINALITY AS b(block, position)
        )
    ),
    version = version + 1,
    updated_at = now()
WHERE tenant_id = 'siansahil'
  AND doc_type = 'page'
  AND key = 'home'
  AND jsonb_typeof(data -> 'blocks') = 'array';
