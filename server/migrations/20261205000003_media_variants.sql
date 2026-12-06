-- Smaller copies of artwork and print photos (e.g. 400 px wide for map squares and
-- gallery cards), made the first time each is asked for and kept here. The originals
-- are never changed.
CREATE TABLE media_variants (
    tenant_id TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    -- The photo's address as stored on the artwork or print, e.g. "/mount_pleasant.jpg".
    source TEXT NOT NULL,
    width INTEGER NOT NULL,
    bytes BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, source, width)
);
