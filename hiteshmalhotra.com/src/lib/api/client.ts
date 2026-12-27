// HTTP client for the content server. Every head renders exactly one tenant,
// chosen at build time by VITE_TENANT_ID; all content comes from
// GET {VITE_CONTENT_API_URL}/api/v1/content/{tenantId}/...

import { notFound } from "@tanstack/react-router";
import type { OrderConfirmation, Survey } from "./types.ts";

function config() {
    const env = (import.meta as any).env;
    const baseUrl = (env.VITE_CONTENT_API_URL as string | undefined)?.replace(/\/+$/, "");
    const tenantId = env.VITE_TENANT_ID as string | undefined;
    if (!baseUrl || !tenantId) {
        throw new Error("VITE_CONTENT_API_URL and VITE_TENANT_ID must be set for this head.");
    }
    return { baseUrl, tenantId };
}

/** A non-2xx response from the content server: `{ error, message }`. */
export class ContentApiError extends Error {
    constructor(
        public readonly status: number,
        public readonly code: string,
        message: string,
    ) {
        super(message);
        this.name = "ContentApiError";
    }

    get isNotFound() {
        return this.status === 404;
    }
}

/** GET a tenant-scoped content path, e.g. `contentGet("/pages/about")`. */
export async function contentGet<T>(path: string, query?: Record<string, string | undefined>): Promise<T> {
    const { baseUrl, tenantId } = config();
    const url = new URL(`${baseUrl}/api/v1/content/${encodeURIComponent(tenantId)}${path}`);
    for (const [key, value] of Object.entries(query ?? {})) {
        if (value) url.searchParams.set(key, value);
    }

    const response = await fetch(url, { headers: { Accept: "application/json" } });
    if (!response.ok) {
        const body = (await response.json().catch(() => ({}))) as { error?: string; message?: string };
        // A missing page/product/etc. renders the site's 404 page. (An unknown
        // tenant is "tenant_not_found" and stays an error: that's misconfiguration.)
        if (body.error === "not_found") throw notFound();
        throw new ContentApiError(
            response.status,
            body.error ?? "unknown_error",
            body.message ?? `Content request failed (${response.status}) for ${path}`,
        );
    }
    return response.json() as Promise<T>;
}

/**
 * Start a Stripe checkout for `quantity` copies of a print. Resolves to the checkout
 * page's url; throws with the server's message (e.g. too many copies) otherwise.
 */
export async function startPrintCheckout(slug: string, quantity: number): Promise<string> {
    const { baseUrl, tenantId } = config();
    const response = await fetch(
        `${baseUrl}/api/v1/checkout/${encodeURIComponent(tenantId)}/prints/${encodeURIComponent(slug)}`,
        {
            method: "POST",
            headers: { "Content-Type": "application/json", Accept: "application/json" },
            body: JSON.stringify({ quantity }),
        },
    );
    const body = (await response.json().catch(() => ({}))) as { url?: string; message?: string };
    if (!response.ok || !body.url) {
        throw new Error(body.message ?? `Checkout failed (${response.status})`);
    }
    return body.url;
}

/**
 * Count one view of a painting or print page: once per page per browser visit, and
 * nothing about the visitor (no cookies). Fire and forget: never gets in the way.
 */
export function recordView(kind: "artwork" | "print", slug: string): void {
    if (typeof window === "undefined" || !slug) return;
    const seen = `viewed:${kind}:${slug}`;
    try {
        if (sessionStorage.getItem(seen)) return;
        sessionStorage.setItem(seen, "1");
    } catch {
        // Storage blocked (private mode): count it anyway.
    }
    const { baseUrl, tenantId } = config();
    // Plain text, so the browser sends it straight away without asking the server first.
    fetch(`${baseUrl}/api/v1/views/${encodeURIComponent(tenantId)}`, {
        method: "POST",
        headers: { "Content-Type": "text/plain" },
        body: JSON.stringify({ kind, slug }),
        keepalive: true,
    }).catch(() => {});
}

/** Start a Stripe checkout for `quantity` of a shop item (e.g. spindles, picked up). */
export async function startSupplyCheckout(slug: string, quantity: number): Promise<string> {
    const { baseUrl, tenantId } = config();
    const response = await fetch(
        `${baseUrl}/api/v1/checkout/${encodeURIComponent(tenantId)}/supplies/${encodeURIComponent(slug)}`,
        {
            method: "POST",
            headers: { "Content-Type": "application/json", Accept: "application/json" },
            body: JSON.stringify({ quantity }),
        },
    );
    const body = (await response.json().catch(() => ({}))) as { url?: string; message?: string };
    if (!response.ok || !body.url) {
        throw new Error(body.message ?? `Checkout failed (${response.status})`);
    }
    return body.url;
}

/** Start a Stripe checkout for an original painting. Resolves to the checkout page's url. */
export async function startOriginalCheckout(slug: string): Promise<string> {
    const { baseUrl, tenantId } = config();
    const response = await fetch(
        `${baseUrl}/api/v1/checkout/${encodeURIComponent(tenantId)}/originals/${encodeURIComponent(slug)}`,
        { method: "POST", headers: { Accept: "application/json" } },
    );
    const body = (await response.json().catch(() => ({}))) as { url?: string; message?: string };
    if (!response.ok || !body.url) {
        throw new Error(body.message ?? `Checkout failed (${response.status})`);
    }
    return body.url;
}

/** The order confirmation for a finished checkout (`?session_id=` on the thank-you page). */
export async function getOrderConfirmation(sessionId: string): Promise<OrderConfirmation> {
    const { baseUrl, tenantId } = config();
    const response = await fetch(
        `${baseUrl}/api/v1/checkout/${encodeURIComponent(tenantId)}/sessions/${encodeURIComponent(sessionId)}`,
        { headers: { Accept: "application/json" } },
    );
    if (!response.ok) throw new ContentApiError(response.status, "order_unavailable", `Order lookup failed (${response.status})`);
    return response.json() as Promise<OrderConfirmation>;
}

/** "How did you hear about us?" and its answers. */
export async function getSurvey(): Promise<Survey> {
    const { baseUrl, tenantId } = config();
    const response = await fetch(`${baseUrl}/api/v1/survey/${encodeURIComponent(tenantId)}`, { headers: { Accept: "application/json" } });
    if (!response.ok) throw new ContentApiError(response.status, "survey_unavailable", `Survey failed to load (${response.status})`);
    return response.json() as Promise<Survey>;
}

/** Record a survey answer (one per order when `sessionId` is given). Resolves true on success. */
export async function answerSurvey(source: string, sessionId?: string): Promise<boolean> {
    const { baseUrl, tenantId } = config();
    const response = await fetch(`${baseUrl}/api/v1/survey/${encodeURIComponent(tenantId)}`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        body: JSON.stringify(sessionId ? { source, sessionId } : { source }),
    });
    return response.ok;
}

/**
 * Add an address to this tenant's mailing list on the content server, which
 * stores it and emails the tenant a notification. Resolves true on success.
 */
export async function subscribeToMailingList(email: string): Promise<boolean> {
    const { baseUrl, tenantId } = config();
    const response = await fetch(`${baseUrl}/api/v1/mailing-list/${encodeURIComponent(tenantId)}/subscribers`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        body: JSON.stringify({ email }),
    });
    return response.ok;
}

/**
 * Send a website form (contact, commission, inquiry) to be saved for the dashboard's
 * Messages page. Throws with the server's message if it's refused.
 */
export async function sendFormMessage(submission: unknown): Promise<void> {
    const { baseUrl, tenantId } = config();
    const response = await fetch(`${baseUrl}/api/v1/forms/${encodeURIComponent(tenantId)}/submissions`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        body: JSON.stringify(submission),
    });
    if (!response.ok) {
        const body = (await response.json().catch(() => ({}))) as { message?: string };
        throw new Error(body.message ?? `The form couldn't be sent (${response.status})`);
    }
}

/**
 * A smaller copy of one of the site's artwork or print photos, made and kept by the content
 * server (400, 1000 or 2000 px wide). Full-size scans can be many megabytes; this is what
 * cards, thumbnails and page images load. Other images are returned unchanged.
 */
export function sizedImageUrl(url: string, width: number): string {
    if (!url || url.startsWith("data:") || url.startsWith("blob:")) return url;
    try {
        const { baseUrl, tenantId } = config();
        return `${baseUrl}/api/v1/media/${encodeURIComponent(tenantId)}/sized?src=${encodeURIComponent(url)}&w=${width}`;
    } catch {
        return url;
    }
}
