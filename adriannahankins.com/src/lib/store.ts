// What an artwork has for sale. Prints are their own listings (see /prints and
// ProductDoc.prints); on the artwork itself the dashboard only records whether
// the original is available (by inquiry, no price). Works sold off-platform
// carry an `availability` instead (status, optional display price).
import type { Availability, ArtworkStore, SiteLabels } from "@/lib/api/types.ts";

export interface ForSale {
    /** The original painting is offered (by inquiry, or online when it has a price). */
    originalAvailable: boolean;
    /** Set when the original can be bought online: its price. */
    originalPriceCents?: number;
    currency: string;
}

export function forSale(store: ArtworkStore | undefined, fallbackCurrency: string): ForSale {
    const online = store?.originalAvailable && store.original?.active ? store.original.priceCents : undefined;
    return {
        originalAvailable: Boolean(store?.originalAvailable),
        originalPriceCents: online,
        currency: (store?.currency || fallbackCurrency || "CAD").toUpperCase(),
    };
}

/** "$1,600 CAD": the amount with its plain symbol, then the currency's code. */
export function formatPrice(cents: number, currency: string, locale?: string): string {
    const code = (currency || "CAD").toUpperCase();
    try {
        const amount = new Intl.NumberFormat(locale || undefined, {
            style: "currency",
            currency: code,
            currencyDisplay: "narrowSymbol",
            minimumFractionDigits: cents % 100 === 0 ? 0 : 2,
        }).format(cents / 100);
        return `${amount} ${code}`;
    } catch {
        return `${(cents / 100).toFixed(cents % 100 === 0 ? 0 : 2)} ${code}`;
    }
}

/**
 * A price typed as text in the dashboard ("1600", "$850", "$19 a Month!") with its
 * currency: a bare amount becomes "$1,600 CAD"; otherwise " CAD" goes after the first
 * amount. Left alone if it already names a currency (e.g. "USD") or has no amount.
 */
export function withCurrency(text: string, currency: string, locale?: string): string {
    const code = (currency || "CAD").toUpperCase();
    const trimmed = text.trim();
    if (!/\d/.test(trimmed) || /\b(CAD|USD|EUR|GBP|AUD|[A-Z]{3})\b/.test(trimmed)) return trimmed;
    const bare = trimmed.match(/^\$?\s*(\d[\d,]*(?:\.\d{1,2})?)$/);
    if (bare) {
        const cents = Math.round(Number(bare[1].replace(/,/g, "")) * 100);
        if (Number.isFinite(cents)) return formatPrice(cents, code, locale);
    }
    return trimmed.replace(/\$?\d[\d,]*(?:\.\d+)?/, (amount) => `${amount} ${code}`);
}

/**
 * Gallery card text under the title (only when the site's theme.galleryStatus is on):
 * the price or "Available", "Sold", or the unavailable note (e.g. "Personal Collection").
 * Null (nothing shown) for items with no status at all, such as events.
 */
export function cardStatusLabel(
    sale: ForSale,
    availability: Availability | undefined,
    labels: Pick<SiteLabels, "available" | "sold" | "unavailable">,
): string | null {
    if (sale.originalPriceCents) return formatPrice(sale.originalPriceCents, sale.currency);
    if (sale.originalAvailable) return labels.available;
    switch (availability?.status) {
        case "available": return availability.price?.trim() ? withCurrency(availability.price, sale.currency) : labels.available;
        case "sold": return labels.sold;
        // Nothing, unless the artwork has its own note (e.g. "Personal Collection").
        case "unavailable": return availability.label?.trim() || null;
        default: return null;
    }
}
