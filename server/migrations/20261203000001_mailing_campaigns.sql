-- Emails sent from the dashboard to a site's mailing list (e.g. a print drop).

-- Each subscriber gets a secret token for the unsubscribe link in those emails
-- (128 random bits; existing subscribers get one too).
ALTER TABLE mailing_list_subscribers
    ADD COLUMN unsubscribe_token TEXT NOT NULL DEFAULT replace(gen_random_uuid()::text, '-', '');
CREATE UNIQUE INDEX mailing_list_subscribers_unsubscribe_token ON mailing_list_subscribers (unsubscribe_token);

-- A record of each email sent to the list, shown in the dashboard.
CREATE TABLE mailing_campaigns (
    id UUID PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    subject TEXT NOT NULL,
    -- The campaign as written (subject, heading, body, image, button), to reuse later.
    content JSONB NOT NULL,
    sent_by TEXT NOT NULL,
    recipients INTEGER NOT NULL,
    failed INTEGER NOT NULL DEFAULT 0,
    sent_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX mailing_campaigns_tenant_sent_at ON mailing_campaigns (tenant_id, sent_at DESC);
