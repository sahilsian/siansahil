-- All Kinds Railings: no email address anywhere on the site; people get in touch through
-- the quote form (or by phone). Removes the footer's email link, the site's contact and
-- notification addresses, and the email (and the email-delivery section) from the privacy policy.
UPDATE documents
SET data = jsonb_set(
        (data #- '{contact,email}') #- '{integrations,email,recipient}',
        '{nav,footer,groups}',
        (
            SELECT COALESCE(jsonb_agg(
                       jsonb_set(g, '{items}', COALESCE(
                           (SELECT jsonb_agg(i) FROM jsonb_array_elements(g -> 'items') i WHERE i ->> 'to' NOT LIKE 'mailto:%'),
                           '[]'::jsonb))
                       ORDER BY n), '[]'::jsonb)
            FROM jsonb_array_elements(data #> '{nav,footer,groups}') WITH ORDINALITY AS x(g, n)
        )
    ),
    version = version + 1,
    updated_at = now()
WHERE tenant_id = 'allkindsrailings' AND doc_type = 'site' AND key = 'main'
  AND jsonb_typeof(data #> '{nav,footer,groups}') = 'array';

UPDATE documents
SET data = jsonb_set(
        data,
        '{blocks,0,body}',
        to_jsonb(replace(replace(replace(
            data #>> '{blocks,0,body}',
            E'### Email Delivery\n\nEmails about your quote are delivered by Resend, which processes your email address and the message only to deliver it.\n\n',
            ''),
            'You can ask to see, correct or delete your information at any time by emailing quotes@allkindsrailings.ca.',
            'You can ask to see, correct or delete your information at any time by sending us a message through the [quote form](/#quote).'),
            '[quotes@allkindsrailings.ca](mailto:quotes@allkindsrailings.ca)',
            'Send us a message through the [quote form](/#quote), or call [(604) 725-3132](tel:+16047253132).'))
    ),
    version = version + 1,
    updated_at = now()
WHERE tenant_id = 'allkindsrailings' AND doc_type = 'page' AND key = 'privacy-policy'
  AND data #>> '{blocks,0,type}' = 'richText';
