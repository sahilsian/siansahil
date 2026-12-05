-- Print drops ('drop'): a title (e.g. "2026") and the gallery items in it, shown on
-- the website's Drops page as a map.
ALTER TABLE documents DROP CONSTRAINT IF EXISTS documents_doc_type_check;
ALTER TABLE documents
    ADD CONSTRAINT documents_doc_type_check
    CHECK (doc_type IN ('site', 'page', 'product', 'collection', 'form', 'print', 'drop'));
