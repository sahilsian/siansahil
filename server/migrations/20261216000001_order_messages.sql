-- Emails sent to a buyer about their order from the dashboard ("Client communication").
CREATE TABLE order_messages (
    id UUID PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    order_id UUID NOT NULL REFERENCES print_orders (id) ON DELETE CASCADE,
    sent_to TEXT NOT NULL,
    subject TEXT NOT NULL,
    -- The message as written (the dashboard's rich text, stored as markdown).
    body TEXT NOT NULL,
    sent_by TEXT NOT NULL,
    sent_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX order_messages_by_order ON order_messages (tenant_id, order_id, sent_at);
