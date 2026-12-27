import {useEffect, useState} from "react";
import {Link} from "@tanstack/react-router";
import Image from "@/components/image";
import Typography from "@/components/typography";
import {getFontStyles} from "@/components/typography/fonts.ts";
import {useSite} from "@/contexts/site/siteContext.tsx";
import {answerSurvey, getOrderConfirmation, getSurvey} from "@/lib/api/client.ts";
import type {OrderConfirmation} from "@/lib/api/types.ts";
import {formatPrice} from "@/lib/store";

/** Load once on the client (the site has no react-query provider); `null` until loaded or on failure. */
function useLoaded<T>(load: (() => Promise<T>) | null, key: string): T | null {
    const [value, setValue] = useState<T | null>(null);
    useEffect(() => {
        if (!load) return;
        let live = true;
        load().then((v) => { if (live) setValue(v) }).catch(() => {});
        return () => { live = false };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [key]);
    return value;
}

/** Dark outline on the page colour; fills dark on hover (same as the print page's Purchase). */
const OUTLINE_BUTTON =
    "inline-flex h-12 items-center justify-center rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-surface)] px-6 " +
    "font-serif text-[1rem] font-semibold text-[color:var(--color-text)] transition-colors cursor-pointer " +
    "hover:bg-[color:var(--color-text)] hover:text-[color:var(--color-surface)]"

/**
 * The thank-you page after a Stripe checkout: the print's thumbnail and "your order is
 * complete", Stripe's order confirmation, a way to get in touch, "How did you hear about
 * us?", and Back to Gallery. Works without a `sessionId` (or if the order can't be loaded):
 * then only the confirmation box is left out.
 */
const Completion = ({sessionId}: {sessionId?: string}) => {
    const {labels} = useSite();
    const order = useLoaded(sessionId ? () => getOrderConfirmation(sessionId) : null, sessionId ?? "");
    const image = order?.print?.image;

    return (
        <div className="mx-auto w-full max-w-[46.25rem] space-y-10">
            {/* Small "Thank you", the print's photo at half width, then the (smaller) status. */}
            <div className="space-y-5">
                <p className={getFontStyles("p")}>{labels.orderThanksTitle ?? "Thank you"}</p>
                {image && <Image image={image} className="h-auto w-full rounded-md border border-gray-300" objectFit="cover" objectPosition="50% 50%" />}
                <div>
                    <Typography level={"4"} value={labels.orderComplete ?? "Your order is complete."} />
                    <p className={`${getFontStyles("small")} text-[0.95rem] text-[var(--color-muted)]`}>
                        {labels.orderEmailSoon ?? "You should receive a copy of this receipt in your email soon."}
                    </p>
                </div>
            </div>

            {order && (
                <div className="space-y-4">
                    <Confirmation order={order} />
                    <DownloadOrder order={order} />
                </div>
            )}

            {/* Get in touch (heading styled like the survey question). */}
            <section className="space-y-3">
                <Typography level={"4"} value={labels.orderQuestions ?? "Have any questions?"} />
                <div className="flex flex-wrap items-center gap-x-4 gap-y-3 font-serif text-[1rem]">
                    <Link to={"/contact" as any} className={OUTLINE_BUTTON}>{labels.contact ?? "Contact"}</Link>
                    {labels.contactEmail && (
                        <span>
                            {labels.orContactEmail ?? "or send me an email at"}{" "}
                            <a href={`mailto:${labels.contactEmail}`} className="underline text-[var(--color-link)] hover:text-[var(--color-link-hover)]">
                                {labels.contactEmail}
                            </a>
                        </span>
                    )}
                </div>
            </section>

            <SurveyBox sessionId={sessionId} />

            {/* The page's main way on: dark, with white text. */}
            <Link
                to={"/products"}
                search={{collection: "gallery", title: undefined} as any}
                className="inline-flex h-12 items-center justify-center rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-text)] px-6 font-serif text-[1rem] font-semibold text-white transition-opacity hover:opacity-85"
            >
                {labels.backToGallery ?? "Back to Gallery"}
            </Link>
        </div>
    );
};

/** Stripe's order confirmation: reference, what was bought, totals, receipt email and address. */
function Confirmation({order}: {order: OrderConfirmation}) {
    const {labels, locale} = useSite();
    const money = (cents: number) => formatPrice(cents, order.currency, locale);
    const address = addressLines(order);
    // Every line is the same size; the heading and the total share one slightly bolder weight.
    const row = (label: string, value: string, strong = false) => (
        <div className={`flex justify-between gap-4 ${strong ? "font-semibold" : ""}`}>
            <span>{label}</span>
            <span className="tabular-nums">{value}</span>
        </div>
    );

    return (
        <section className="rounded-md border-2 border-[color:var(--color-text)] p-6 font-serif text-[1rem] leading-relaxed" aria-label={labels.orderConfirmation ?? "Order confirmation"}>
            <div className="mb-3 flex flex-wrap items-baseline justify-between gap-2">
                <span className="font-semibold">{labels.orderConfirmation ?? "Order confirmation"}</span>
                <span className="text-[var(--color-muted)]">#{order.reference}</span>
            </div>
            <div className="space-y-1">
                {order.print && row(`${order.print.name}${order.quantity > 1 ? ` × ${order.quantity}` : ""}`, money(order.subtotalCents))}
                <div className="space-y-1 border-t border-gray-300 pt-2">
                    {row("Subtotal", money(order.subtotalCents))}
                    {row(order.shippingMethod ? `Shipping · ${order.shippingMethod}` : "Shipping", order.shippingCents > 0 ? money(order.shippingCents) : "Free")}
                    {order.shippingDescription && (
                        <p className="whitespace-pre-line text-[0.95rem] text-[var(--color-muted)]">{order.shippingDescription}</p>
                    )}
                    {order.taxCents > 0 && row("Tax", money(order.taxCents))}
                </div>
                <div className="border-t border-gray-300 pt-2">{row(order.paid ? "Total paid" : "Total", money(order.totalCents), true)}</div>
            </div>
            {(order.email || address.length > 0) && (
                <div className="mt-5 grid gap-4 sm:grid-cols-2">
                    {order.email && (
                        <div>
                            <p className="text-[var(--color-muted)]">Receipt sent to</p>
                            <p className="break-all">{order.email}</p>
                        </div>
                    )}
                    {address.length > 0 && (
                        <div>
                            <p className="text-[var(--color-muted)]">Shipping to</p>
                            {address.map((line) => <p key={line}>{line}</p>)}
                        </div>
                    )}
                </div>
            )}
        </section>
    );
}

/** Address lines for the order ("Name", "1 Main St", "Vancouver BC V5V 1A1", "CA"). */
function addressLines(order: OrderConfirmation): string[] {
    const a = order.shipTo;
    if (!a) return [];
    return [a.name, a.line1, a.line2, [a.city, a.state, a.postal_code].filter(Boolean).join(" "), a.country]
        .filter((line): line is string => !!line && !!line.trim());
}

/** "Download order": the confirmation as a PDF file (made in the browser; jsPDF loads on click). */
function DownloadOrder({order}: {order: OrderConfirmation}) {
    const site = useSite();
    const [busy, setBusy] = useState(false);

    const download = async () => {
        setBusy(true);
        try {
            const {jsPDF} = await import("jspdf");
            const money = (cents: number) => formatPrice(cents, order.currency, site.locale);
            const pdf = new jsPDF({unit: "pt", format: "letter"});
            const left = 56, right = pdf.internal.pageSize.getWidth() - 56;
            let y = 72;
            const line = (label: string, value = "", opts: {bold?: boolean; size?: number; gap?: number} = {}) => {
                pdf.setFont("times", opts.bold ? "bold" : "normal");
                pdf.setFontSize(opts.size ?? 12);
                const wrapped: string[] = pdf.splitTextToSize(label, value ? right - left - 120 : right - left);
                pdf.text(wrapped, left, y);
                if (value) pdf.text(value, right, y, {align: "right"});
                y += wrapped.length * (opts.size ?? 12) * 1.3 + (opts.gap ?? 6);
            };
            const rule = () => { pdf.setDrawColor(190); pdf.line(left, y - 4, right, y - 4); y += 10; };

            line(site.name ?? "Order", "", {size: 22, gap: 4});
            const ordered = order.created ? new Date(order.created * 1000) : new Date();
            line(`Order #${order.reference}`, ordered.toLocaleDateString(site.locale || undefined, {dateStyle: "medium"}), {gap: 18});
            line(site.labels.orderConfirmation ?? "Order confirmation", "", {bold: true, size: 14, gap: 10});
            if (order.print) line(`${order.print.name}${order.quantity > 1 ? ` × ${order.quantity}` : ""}`, money(order.subtotalCents));
            rule();
            line("Subtotal", money(order.subtotalCents));
            line(order.shippingMethod ? `Shipping · ${order.shippingMethod}` : "Shipping", order.shippingCents > 0 ? money(order.shippingCents) : "Free");
            if (order.shippingDescription) line(order.shippingDescription, "", {size: 10});
            if (order.taxCents > 0) line("Tax", money(order.taxCents));
            rule();
            line(order.paid ? "Total paid" : "Total", money(order.totalCents), {bold: true, gap: 24});
            if (order.email) { line("Receipt sent to", "", {bold: true, gap: 2}); line(order.email, "", {gap: 14}); }
            const address = addressLines(order);
            if (address.length) { line("Shipping to", "", {bold: true, gap: 2}); address.forEach((a) => line(a, "", {gap: 2})); }
            if (site.labels.contactEmail) { y += 20; line(`Questions? ${site.labels.contactEmail}`, "", {size: 10}); }

            pdf.save(`order-${order.reference}.pdf`);
        } finally {
            setBusy(false);
        }
    };

    return (
        <button type="button" onClick={download} disabled={busy} className={`${OUTLINE_BUTTON} disabled:cursor-wait disabled:opacity-60`}>
            {site.labels.downloadOrder ?? "Download order (PDF)"}
        </button>
    );
}

/** "How did you hear about us?" as a row of buttons; one click records the answer. */
function SurveyBox({sessionId}: {sessionId?: string}) {
    const {labels} = useSite();
    const survey = useLoaded(getSurvey, "survey");
    const [chosen, setChosen] = useState<string | null>(null);
    const [saved, setSaved] = useState(false);
    if (!survey) return null;

    const choose = async (source: string) => {
        setChosen(source);
        setSaved(await answerSurvey(source, sessionId).catch(() => false));
    };

    return (
        <section className="space-y-3">
            <Typography level={"4"} value={survey.question} />
            <div className="flex flex-wrap gap-2" role="group" aria-label={survey.question}>
                {survey.options.map((option) => {
                    const selected = chosen === option;
                    return (
                        <button
                            key={option}
                            type="button"
                            onClick={() => choose(option)}
                            aria-pressed={selected}
                            className={`rounded-md border-2 border-[color:var(--color-text)] px-4 py-2 font-serif text-[0.95rem] transition-colors cursor-pointer ${
                                selected
                                    ? "bg-[color:var(--color-text)] text-[color:var(--color-surface)]"
                                    : "bg-[color:var(--color-surface)] text-[color:var(--color-text)] hover:bg-black/5"
                            }`}
                        >
                            {option}
                        </button>
                    );
                })}
            </div>
            {saved && <p className={`${getFontStyles("p")} text-[var(--color-muted)]`} role="status">{labels.surveyThanks ?? "Thanks for letting me know!"}</p>}
        </section>
    );
}

export default Completion;
