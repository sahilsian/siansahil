import {useState} from "react";
import {Link} from "@tanstack/react-router";
import Typography from "@/components/typography";
import Breadcrumb from "@/components/breadcrumb";
import RichText from "@/components/richText";
import InquiryButton from "@/components/inquiryDialog";
import MailingList2 from "@/components/mailingList2";
import {useSite} from "@/contexts/site/siteContext.tsx";
import {formatPrice} from "@/lib/store";
import {getFontStyles} from "@/components/typography/fonts.ts";
import {startPrintCheckout} from "@/lib/api/client.ts";
import TabbedContent, {type Tab} from "@/components/tabbedContent";
import PageBlocks from "@/components/renderers/pageBlocks";
import type {Block, PrintDoc, PrintOption} from "@/lib/api/types.ts";
import PrintGallery from "./gallery.tsx";
import {printListName} from "./list.tsx";

/** Dark outline on the page colour; fills dark on hover. */
const OUTLINE_BUTTON =
    "inline-flex h-12 items-center justify-center rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-surface)] px-8 " +
    "font-serif text-[1rem] font-semibold text-[color:var(--color-text)] transition-colors cursor-pointer " +
    "hover:bg-[color:var(--color-text)] hover:text-[color:var(--color-surface)] disabled:cursor-not-allowed disabled:opacity-50 " +
    "disabled:hover:bg-[color:var(--color-surface)] disabled:hover:text-[color:var(--color-text)]"

/** The site's FAQ (from the FAQ page). */
export interface PrintFaq {
    title: string;
    block: Block;
}

/**
 * One print: a full-height hero split 1:1. Left, its photos (arrows to step through);
 * right, breadcrumb, title, price, size options, description, quantity + Purchase, then
 * the painting's Story / Details tabs. Below, centred: the FAQ (just above the mailing list).
 */
const PrintLayout = ({print, tabs = [], faq}: {print: PrintDoc; tabs?: Tab[]; faq?: PrintFaq | null}) => {
    const {labels, locale} = useSite();
    const images = print.images.length > 0 ? print.images : print.artwork.image ? [print.artwork.image] : [];
    const price = formatPrice(print.priceCents, print.currency.toUpperCase(), locale);
    // This print's size first if the server sent no options (an older server).
    const options: PrintOption[] = print.options?.length ? print.options : [{slug: print.slug, sizeLabel: print.sizeLabel, editionSize: print.editionSize, priceCents: print.priceCents, soldOut: !!print.soldOut, comingSoon: !!print.comingSoon}];
    /** A print with a number of copies is a limited edition: "Limited edition of 15"; else "Open edition". */
    const edition = (option: PrintOption) =>
        option.editionSize
            ? `${labels.editionOf ?? "Limited edition of"} ${option.editionSize}`
            : (labels.openEdition ?? "Open edition");

    return (
        <>
        {/* Starts at the very top, under the fixed header, so nothing can open up between
            them; only the text column leaves room for the header. */}
        <section className="flex flex-col md:flex-row">
            <div className="h-[75svh] w-full md:h-svh md:w-1/2">
                <PrintGallery images={images} />
            </div>

            <div
                className="flex w-full flex-col justify-center gap-6 px-6 py-12 md:w-1/2 md:px-16 lg:px-22 md:pt-[calc(var(--header-h,4rem)_+_3rem)]"
            >
                <Breadcrumb items={[
                    {label: labels.prints ?? "Prints", to: "/prints"},
                    {label: print.artwork.title, to: "/products/$slug", params: {slug: print.artwork.slug}},
                    {label: print.title},
                ]} />

                <div className="space-y-2">
                    <Typography level={"1"} value={print.artwork.title} />
                    <p className={`${getFontStyles("p")} text-[var(--color-muted)]`}>{price}</p>
                </div>

                <div className="flex flex-wrap gap-2" role="group" aria-label={labels.size}>
                    {options.map((option) => {
                        const selected = option.slug === print.slug;
                        return (
                            <Link
                                key={option.slug}
                                to={"/prints/$slug"}
                                params={{slug: option.slug}}
                                replace
                                resetScroll={false}
                                aria-current={selected ? "true" : undefined}
                                className={`rounded-md border-2 px-4 py-2 font-serif text-[0.95rem] transition-colors ${
                                    selected
                                        ? "border-[color:var(--color-text)] bg-[color:var(--color-text)] text-[color:var(--color-surface)]"
                                        : "border-[color:var(--color-text)] bg-[color:var(--color-surface)] text-[color:var(--color-text)] hover:bg-black/5"
                                } ${option.soldOut ? "line-through opacity-60" : ""}`}
                            >
                                {option.sizeLabel}
                                <span className={"opacity-70"}> · {edition(option)}</span>
                            </Link>
                        );
                    })}
                </div>

                {print.description && <RichText richText={print.description} />}

                <PurchaseRow print={print} />

                {print.purchasable && !print.soldOut && <ShippingOptions print={print} />}

                {/* The painting's Story / Details tabs, across the full width of this column. */}
                {tabs.length > 0 && (
                    <div className="mt-4 w-full">
                        <TabbedContent tabs={tabs} />
                    </div>
                )}
            </div>
        </section>

        {faq && (
            <section className="mx-auto w-full max-w-[46.25rem] px-6 py-16 md:px-0">
                <Typography level={"3"} value={faq.title} />
                <div className="mt-4">
                    <PageBlocks blocks={[faq.block]} />
                </div>
            </section>
        )}
        </>
    );
};

/** The shipping options buyers choose from at checkout, each with its price and description
 *  (e.g. where to pick up): Stripe's checkout only shows their names. */
const ShippingOptions = ({print}: {print: PrintDoc}) => {
    const {labels, locale} = useSite();
    const options = print.shipping ?? [];
    if (options.length === 0) return null;
    return (
        <section className="space-y-3 font-serif text-[0.95rem] leading-relaxed" aria-label={labels.shippingOptions ?? "Shipping & pickup"}>
            <p className="font-semibold">{labels.shippingOptions ?? "Shipping & pickup"}</p>
            <ul className="space-y-3">
                {options.map((option) => (
                    <li key={option.label}>
                        <div className="flex justify-between gap-4">
                            <span>{option.label}</span>
                            <span className="tabular-nums text-[var(--color-muted)]">
                                {option.amountCents > 0 ? formatPrice(option.amountCents, print.currency.toUpperCase(), locale) : (labels.free ?? "Free")}
                            </span>
                        </div>
                        {option.description && <p className="whitespace-pre-line text-[var(--color-muted)]">{option.description}</p>}
                    </li>
                ))}
            </ul>
        </section>
    );
};

/** Quantity + Purchase when it's on sale; otherwise Sold out, Coming soon or Inquire. */
const PurchaseRow = ({print}: {print: PrintDoc}) => {
    const {labels} = useSite();
    const max = Math.max(0, print.maxQuantity ?? 1);
    const [quantity, setQuantity] = useState(1);
    const [pending, setPending] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);

    if (print.soldOut || (print.purchasable && max === 0)) {
        return <p className={`${getFontStyles("p")} font-semibold text-[var(--color-sold)]`}>{labels.soldOut ?? "Sold out"}</p>;
    }
    if (print.comingSoon) {
        return (
            <div className="flex flex-col items-start gap-4">
                <button type="button" disabled className={OUTLINE_BUTTON}>{labels.comingSoon ?? "Coming soon"}</button>
                <MailingList2 />
            </div>
        );
    }
    if (!print.purchasable) {
        return <InquiryButton title={printListName(print)} kind={"print"} label={labels.inquire ?? "Inquire"} className={`${OUTLINE_BUTTON} self-start`} />;
    }

    const purchase = async () => {
        setPending(true);
        setProblem(null);
        try {
            window.location.assign(await startPrintCheckout(print.slug, quantity));
        } catch (error) {
            setProblem(error instanceof Error && error.message ? error.message : (labels.checkoutError ?? "Checkout couldn't be opened. Please try again."));
            setPending(false);
        }
    };

    const stepClass = "flex h-full w-11 items-center justify-center text-[1.3rem] font-semibold cursor-pointer hover:bg-black/5 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:bg-transparent";
    return (
        <div className="space-y-3">
            <div className="flex flex-wrap items-center gap-3">
                <div className="flex h-12 items-center overflow-hidden rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-surface)] text-[color:var(--color-text)]" role="group" aria-label={labels.quantity ?? "Quantity"}>
                    <button type="button" className={stepClass} onClick={() => setQuantity((q) => Math.max(1, q - 1))} disabled={quantity <= 1} aria-label={labels.decreaseQuantity ?? "Decrease quantity"}>−</button>
                    <output className="w-8 text-center font-serif tabular-nums" aria-live="polite">{quantity}</output>
                    <button type="button" className={stepClass} onClick={() => setQuantity((q) => Math.min(max, q + 1))} disabled={quantity >= max} aria-label={labels.increaseQuantity ?? "Increase quantity"}>+</button>
                </div>
                <button type="button" className={OUTLINE_BUTTON} onClick={purchase} disabled={pending}>
                    {labels.purchase ?? "Purchase"}
                </button>
            </div>
            {problem && <p role="alert" className="text-[0.95rem] text-[var(--color-sold)]">{problem}</p>}
        </div>
    );
};

export default PrintLayout;
