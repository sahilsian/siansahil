-- Bring hiteshmalhotra.com and adriannahankins.com up to siansahil.com's pages:
--   * a FAQ page (questions in categories; also shown at the bottom of print pages)
--   * a Privacy policy page, matching what the system collects, with each site's contact email
--   * a Contact page and form for hiteshmalhotra.com (it only had Inquire)
-- and the matching menu links (header and footer). Only adds what's missing: a site that
-- already has one of these pages, or a link to it, is left as it is. Every page's text can
-- then be edited from the dashboard.

-- ---------------------------------------------------------------- FAQ
INSERT INTO documents (tenant_id, doc_type, key, data)
SELECT t.id, 'page', 'faq', jsonb_build_object(
    '$type', 'page',
    'slug', 'faq',
    'seo', jsonb_build_object(
        'title', 'FAQ — ' || COALESCE(site.data ->> 'name', t.id),
        'description', 'Answers to common questions.'
    ),
    'layout', jsonb_build_object('title', 'FAQ', 'description', 'Answers to common questions.'),
    'blocks', jsonb_build_array(jsonb_build_object(
        'type', 'faq',
        'categories', jsonb_build_array(jsonb_build_object(
            'title', 'General',
            'items', jsonb_build_array(jsonb_build_object(
                'question', 'How do I get in touch?',
                'answer', CASE t.id
                    WHEN 'hiteshmalhotra' THEN 'Send a message through the [inquiry form](/inquire) or the [contact form](/contact).'
                    ELSE 'Send a message through the [contact form](/contact).'
                END
            ))
        ))
    ))
)
FROM tenants t
LEFT JOIN documents site ON site.tenant_id = t.id AND site.doc_type = 'site' AND site.key = 'main'
WHERE t.id IN ('hiteshmalhotra', 'adriannahankins')
ON CONFLICT (tenant_id, doc_type, key) DO NOTHING;

-- ---------------------------------------------------------------- Privacy policy
INSERT INTO documents (tenant_id, doc_type, key, data)
SELECT t.id, 'page', 'privacy-policy', jsonb_build_object(
    '$type', 'page',
    'slug', 'privacy-policy',
    'seo', jsonb_build_object(
        'title', 'Privacy Policy — ' || COALESCE(site.data ->> 'name', t.id),
        'description', 'What information this site collects, how it''s used, and who it''s shared with.'
    ),
    'layout', jsonb_build_object('title', 'Privacy Policy', 'description', ''),
    'blocks', jsonb_build_array(jsonb_build_object(
        'type', 'richText',
        'body', replace(replace(
$policy$This policy explains what information {domain} collects, how it's used, and who it's shared with.

### Information We Collect

- **Mailing list:** your email address, if you sign up.
- **Messages:** your name, email, message and any files you attach, if you use a contact or inquiry form.
- **Orders:** if you buy something, your name, email, phone number and shipping address. Card details are handled by Stripe and never reach this site.
- **Page views:** how many times each page is viewed, without recording anything about who viewed it.

We don't use cookies or advertising trackers.

### How We Use Your Information

Your information is used only to send you updates you asked for, to answer your messages, and to fulfil and support your orders (and for our business records). We do not sell or rent your information to anyone.

### Payments Through Stripe

Payments happen on Stripe's secure checkout. Stripe's privacy policy is at [stripe.com/privacy](https://stripe.com/privacy).

### Email Delivery

Emails (mailing list updates, replies and order messages) are delivered by Resend, which processes your email address and the message only to deliver it.

### Your Rights

You can unsubscribe from the mailing list at any time using the link in any email, or ask to see, correct or delete your information by emailing {email}.

### Changes to This Policy

If this policy changes, this page will be updated.

### Contact

[{email}](mailto:{email})$policy$,
            '{domain}', COALESCE(NULLIF(regexp_replace(site.data ->> 'url', '^https?://(www\.)?|/+$', '', 'g'), ''), 'this site')),
            '{email}', COALESCE(site.data -> 'contact' ->> 'email', site.data -> 'integrations' -> 'email' ->> 'recipient', ''))
    ))
)
FROM tenants t
LEFT JOIN documents site ON site.tenant_id = t.id AND site.doc_type = 'site' AND site.key = 'main'
WHERE t.id IN ('hiteshmalhotra', 'adriannahankins')
ON CONFLICT (tenant_id, doc_type, key) DO NOTHING;

-- ---------------------------------------------------------------- Contact (Hitesh)
INSERT INTO documents (tenant_id, doc_type, key, data)
SELECT t.id, 'form', 'contact', $form${
    "$type": "form",
    "id": "contact",
    "title": "Contact",
    "description": "For any questions, send Hitesh a message using the form below.",
    "successMessage": "Thank you! Hitesh will be in touch soon.",
    "fields": [
        { "id": "name", "name": "Name", "placeholder": "Your full name", "required": true, "metadata": { "fieldType": "text" } },
        { "id": "email", "name": "Email", "placeholder": "you@example.com", "required": true, "metadata": { "fieldType": "email" } },
        { "id": "message", "name": "Message", "placeholder": "Your message", "required": true, "metadata": { "fieldType": "textarea" } },
        { "id": "submit", "name": "Send", "metadata": { "fieldType": "submit" } }
    ]
}$form$::jsonb
FROM tenants t
WHERE t.id = 'hiteshmalhotra'
ON CONFLICT (tenant_id, doc_type, key) DO NOTHING;

INSERT INTO documents (tenant_id, doc_type, key, data)
SELECT t.id, 'page', 'contact', $page${
    "$type": "page",
    "slug": "contact",
    "seo": { "title": "Contact — Hitesh Malhotra", "description": "Send Hitesh Malhotra a message." },
    "blocks": [{ "type": "form", "formId": "contact" }]
}$page$::jsonb
FROM tenants t
WHERE t.id = 'hiteshmalhotra'
ON CONFLICT (tenant_id, doc_type, key) DO NOTHING;

-- ---------------------------------------------------------------- Menu links
-- Append a link to a list of nav items unless one already goes there.
CREATE FUNCTION pg_temp.with_link(items jsonb, link jsonb) RETURNS jsonb AS $$
    SELECT CASE
        WHEN jsonb_typeof(items) <> 'array' THEN items
        WHEN EXISTS (SELECT 1 FROM jsonb_array_elements(items) i WHERE i ->> 'to' = link ->> 'to') THEN items
        ELSE items || jsonb_build_array(link)
    END
$$ LANGUAGE sql IMMUTABLE;

-- Hitesh: FAQ and Contact in the header; FAQ, Contact and Privacy Policy in the footer.
UPDATE documents
SET data = jsonb_set(
        jsonb_set(
            data,
            '{nav,header,items}',
            pg_temp.with_link(pg_temp.with_link(data #> '{nav,header,items}', '{"label":"FAQ","to":"/faq"}'), '{"label":"Contact","to":"/contact"}')
        ),
        '{nav,footer,groups,0,items}',
        pg_temp.with_link(
            pg_temp.with_link(pg_temp.with_link(data #> '{nav,footer,groups,0,items}', '{"label":"FAQ","to":"/faq"}'), '{"label":"Contact","to":"/contact"}'),
            '{"label":"Privacy Policy","to":"/privacy-policy"}'
        )
    ),
    version = version + 1,
    updated_at = now()
WHERE tenant_id = 'hiteshmalhotra' AND doc_type = 'site' AND key = 'main'
  AND jsonb_typeof(data #> '{nav,header,items}') = 'array'
  AND jsonb_typeof(data #> '{nav,footer,groups,0,items}') = 'array';

-- Adrianna (lower-case labels with a full stop, like her others): FAQ in the header;
-- FAQ and Privacy Policy in the footer.
UPDATE documents
SET data = jsonb_set(
        jsonb_set(data, '{nav,header,items}', pg_temp.with_link(data #> '{nav,header,items}', '{"label":"faq.","to":"/faq"}')),
        '{nav,footer,groups,0,items}',
        pg_temp.with_link(
            pg_temp.with_link(data #> '{nav,footer,groups,0,items}', '{"label":"faq.","to":"/faq"}'),
            '{"label":"privacy policy.","to":"/privacy-policy"}'
        )
    ),
    version = version + 1,
    updated_at = now()
WHERE tenant_id = 'adriannahankins' AND doc_type = 'site' AND key = 'main'
  AND jsonb_typeof(data #> '{nav,header,items}') = 'array'
  AND jsonb_typeof(data #> '{nav,footer,groups,0,items}') = 'array';
