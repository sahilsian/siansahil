-- FAQ blocks now hold categories of questions:
--   { "type": "faq", "categories": [{ "title": "...", "items": [{ "question", "answer" }] }] }
-- Existing FAQs (one plain "items" list) become a single "General" category.
UPDATE documents
SET data = jsonb_set(
        data,
        '{blocks}',
        (
            SELECT jsonb_agg(
                       CASE
                           WHEN block ->> 'type' = 'faq' AND block ? 'items' AND NOT block ? 'categories'
                               THEN (block - 'items') || jsonb_build_object(
                                   'categories',
                                   jsonb_build_array(jsonb_build_object('title', 'General', 'items', block -> 'items'))
                               )
                           ELSE block
                       END
                       ORDER BY position
                   )
            FROM jsonb_array_elements(data -> 'blocks') WITH ORDINALITY AS b(block, position)
        )
    ),
    version = version + 1,
    updated_at = now()
WHERE doc_type = 'page'
  AND jsonb_typeof(data -> 'blocks') = 'array'
  AND EXISTS (
      SELECT 1 FROM jsonb_array_elements(data -> 'blocks') AS b(block)
      WHERE block ->> 'type' = 'faq' AND block ? 'items' AND NOT block ? 'categories'
  );
