/**
 * Google Ads conversion tracking, for sites that set `integrations.googleAds` in their site
 * document ({ id: "AW-…", conversionLabel: "…" }). Nothing is loaded for other sites.
 */
import type { SiteDoc } from "@/lib/api/types.ts";

export interface GoogleAds {
    id: string;
    conversionLabel?: string;
}

/** The site's Google Ads settings, if it has valid ones. */
export function googleAdsOf(site: SiteDoc): GoogleAds | null {
    const ads = site.integrations?.googleAds;
    const id = ads?.id?.trim();
    if (!id || !/^AW-\d+$/.test(id)) return null;
    const label = ads?.conversionLabel?.trim();
    return { id, conversionLabel: label && /^[\w-]+$/.test(label) ? label : undefined };
}

/** The inline script that starts gtag for `id` (the library itself loads from Google). */
export const gtagBootstrap = (id: string) =>
    `window.dataLayer=window.dataLayer||[];function gtag(){dataLayer.push(arguments)}gtag('js',new Date());gtag('config',${JSON.stringify(id)});`;

/** A form was sent: report it to Google Ads as a lead (when the site tracks conversions). */
export function trackLeadConversion(): void {
    if (typeof window === "undefined") return;
    const w = window as unknown as { gtag?: (...args: unknown[]) => void; __googleAds?: GoogleAds };
    const ads = w.__googleAds;
    if (!ads?.conversionLabel || typeof w.gtag !== "function") return;
    w.gtag("event", "conversion", { send_to: `${ads.id}/${ads.conversionLabel}` });
}
