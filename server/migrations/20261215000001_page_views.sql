-- How many times each painting and print page is viewed, per day. Only counts: no
-- cookies, no addresses, nothing about who viewed it.
CREATE TABLE page_views (
    tenant_id TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    -- 'artwork' (a painting's page) or 'print' (a print's page).
    kind TEXT NOT NULL CHECK (kind IN ('artwork', 'print')),
    slug TEXT NOT NULL,
    day DATE NOT NULL,
    views INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (tenant_id, kind, slug, day)
);
