-- "How did you hear about us?" answers from the order-complete page.
CREATE TABLE survey_responses (
    id UUID PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    -- One of the site's options, e.g. "Instagram".
    source TEXT NOT NULL,
    -- The checkout it followed, if any: one answer per order (a later click replaces it).
    stripe_session_id TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX survey_responses_one_per_order ON survey_responses (tenant_id, stripe_session_id)
    WHERE stripe_session_id IS NOT NULL;
CREATE INDEX survey_responses_by_tenant ON survey_responses (tenant_id, created_at DESC);
