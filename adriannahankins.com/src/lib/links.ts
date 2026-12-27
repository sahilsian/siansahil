/**
 * Links that aren't pages of the site: phone numbers (tel:), email (mailto:) and jumps to
 * a section of a page ("#quote", "/#quote"). They're plain links, opened in place.
 */
export const isPlainHref = (to: string) => /^(tel:|mailto:|sms:)/i.test(to) || to.includes("#");
