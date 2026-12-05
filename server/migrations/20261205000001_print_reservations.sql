-- Copies of a limited edition held while a buyer is in Stripe's checkout, so two
-- people can't both pay for the last copy. A hold ends when its checkout is paid
-- (the order then counts instead), when Stripe expires the checkout (30 minutes),
-- or at `expires_at`, whichever comes first.
CREATE TABLE print_reservations (
    id UUID PRIMARY KEY,
    tenant_id TEXT NOT NULL REFERENCES tenants (id) ON DELETE CASCADE,
    print_slug TEXT NOT NULL,
    quantity INTEGER NOT NULL CHECK (quantity > 0),
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX print_reservations_by_print ON print_reservations (tenant_id, print_slug, expires_at);
