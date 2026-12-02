-- Which shipping option the buyer chose, by name as it was at checkout
-- (e.g. "Canadian shipping", "Hand delivery (Lower Mainland)", "Free local pickup").
ALTER TABLE print_orders ADD COLUMN shipping_method TEXT;
