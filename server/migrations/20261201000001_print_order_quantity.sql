-- Copies bought in one checkout (the print page lets buyers choose a quantity).
-- Older orders came through payment links, which always sold one copy.
ALTER TABLE print_orders ADD COLUMN quantity INTEGER NOT NULL DEFAULT 1 CHECK (quantity > 0);
