-- Messages sent from the websites' contact, commission and inquiry forms,
-- read in the dashboard (Messages) instead of being emailed.
CREATE TABLE form_submissions (
    id UUID PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    -- e.g. "contact", "commission", "print-inquiry".
    form_id TEXT NOT NULL,
    -- e.g. "Commission", "Print inquiry: Mount Pleasant".
    form_title TEXT NOT NULL,
    -- Picked out of the fields for the list (and Reply).
    name TEXT,
    email TEXT,
    -- [{ name, section?, value, attachments?: [{ id, filename, contentType, sizeBytes }] }]
    fields JSONB NOT NULL,
    -- The page the form was sent from.
    page_url TEXT,
    read_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX form_submissions_by_tenant ON form_submissions (tenant_id, created_at DESC);

-- Files sent with a form (e.g. reference photos for a commission). Only the
-- dashboard serves them, to a signed-in user of that site.
CREATE TABLE form_attachments (
    id UUID PRIMARY KEY,
    submission_id UUID NOT NULL REFERENCES form_submissions (id) ON DELETE CASCADE,
    filename TEXT NOT NULL,
    content_type TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    bytes BYTEA NOT NULL
);

CREATE INDEX form_attachments_by_submission ON form_attachments (submission_id);
