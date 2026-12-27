-- Supplies: building materials sold by the unit at one price, paid online and picked up
-- at the yard (e.g. All Kinds Railings' spindles). See src/dashboard/supplies.rs.
ALTER TABLE documents DROP CONSTRAINT IF EXISTS documents_doc_type_check;
ALTER TABLE documents
    ADD CONSTRAINT documents_doc_type_check
    CHECK (doc_type IN ('site', 'page', 'product', 'collection', 'form', 'print', 'drop', 'supply'));

-- All Kinds Railings sells spindles: $11.99 each (tax added at checkout), pickup only.
-- Its Stripe product is made the first time it's saved in the dashboard (Shop).
INSERT INTO documents (tenant_id, doc_type, key, data)
SELECT t.id, 'supply', 'spindle', $json${
    "$type": "supply",
    "slug": "spindle",
    "name": "Railing spindle",
    "description": "",
    "images": [],
    "specs": [],
    "unit": "spindle",
    "priceCents": 1199,
    "currency": "cad",
    "maxQuantity": 1000,
    "pickupAddress": "7047 149 St, Surrey, BC",
    "active": true
}$json$::jsonb
FROM tenants t
WHERE t.id = 'allkindsrailings'
ON CONFLICT (tenant_id, doc_type, key) DO NOTHING;

-- Its menu gets a Shop link (before the phone number), and the site a shop.
UPDATE documents
SET data = jsonb_set(
        jsonb_set(data, '{features}', COALESCE(data -> 'features', '{}'::jsonb) || '{"shop": true}'),
        '{nav,header,items}',
        CASE
            WHEN EXISTS (SELECT 1 FROM jsonb_array_elements(data #> '{nav,header,items}') i WHERE i ->> 'to' LIKE '/shop%')
                THEN data #> '{nav,header,items}'
            ELSE '[{"label": "Shop spindles", "to": "/shop/spindle"}]'::jsonb || (data #> '{nav,header,items}')
        END
    ),
    version = version + 1,
    updated_at = now()
WHERE tenant_id = 'allkindsrailings' AND doc_type = 'site' AND key = 'main'
  AND jsonb_typeof(data #> '{nav,header,items}') = 'array';
