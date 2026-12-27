import Typography from "@/components/typography";
import Spacer from "@/components/spacer";
import {Media} from "@/layouts/product/media.tsx";
import TabbedContent, {Tab} from "@/components/tabbedContent";
import {Link} from "@tanstack/react-router";
import {StrapiImage} from "@/components/image";
import {useAppState} from "@/hooks/useAppState.ts";
import Spinner from "@/components/spinner";
import Breadcrumb from "@/components/breadcrumb";
import InquiryButton from "@/components/inquiryDialog";
import type {ArtworkStore, Availability, PrintLink} from "@/lib/api/types.ts";
import {forSale, formatPrice, withCurrency} from "@/lib/store";
import {startOriginalCheckout} from "@/lib/api/client.ts";
import {useState} from "react";
import {getRichFontStyles} from "@/components/typography/richFonts.ts";
import {getButtonType} from "@/components/routerButton/button.ts";
import {useSite} from "@/contexts/site/siteContext.tsx";

interface ContentProps {
    type?: string;
    title: string;
    slug?: string;
    image: StrapiImage;
    images?: StrapiImage[];
    description: string;
    tabs?: Tab[];
    dateCreated?: string;
    material?: string;
    store?: ArtworkStore;
    /** Prints of this painting (each its own listing on /prints). */
    prints?: PrintLink[];
    /** Set on works sold off-platform: status and an optional display price. */
    availability?: Availability;
    /** The newest print drop it's in: the Prints button is named after it. */
    drop?: { slug: string; title: string };
}

/** A year in a title, e.g. 2026. */
const YEAR = /\b(19|20)\d{2}\b/

// Colours from the site theme (colors.link / colors.linkHover).
const LINK_CLASS ="underline text-[var(--color-link)] hover:text-[var(--color-link-hover)]"

export const Content = ({title, slug, description, image, images = [], tabs, store, prints = [], availability, drop}:ContentProps) => {
    const ctx = useAppState()
    const { labels, currency, theme } = useSite()
    const stacked = theme.productLayout === "stacked"
    const sale = forSale(store, currency)
    const originalAvailable = sale.originalAvailable
    // The original can be bought online (a price in the dashboard), unless it's sold.
    const buyOnline = slug && sale.originalPriceCents && availability?.status !== "sold" ? sale.originalPriceCents : undefined
    const forSaleText = (prints.length > 0 || (originalAvailable && !buyOnline))
        ? <ForSaleText title={title} prints={prints} originalAvailable={originalAvailable && !buyOnline} drop={drop} />
        : undefined

    return (
        <div className={"Product relative z-30"}>
            <Breadcrumb items={[
                { label: labels.gallery ?? "Gallery", to: "/products", search: { collection: "gallery", title: undefined } },
                { label: title },
            ]} />
            <Spacer height={"10px"}></Spacer>
            {/* "stacked": one large picture across the page with the text underneath;
                otherwise the picture sits beside the text. */}
            <div className={stacked ? "flex flex-col gap-10" : "flex gap-10 flex-wrap"}>
                <div className={stacked ? "w-full" : 'flex-1'}>
                    <Media images={[image, ...images]} large={stacked}></Media>
                </div>

                <div className={stacked ? "w-full" : "flex-2"}>
                    <div className={'flex items-center gap-3'}>
                        <Typography value={title} level={"2"}></Typography>
                        <div className={''}>
                            {ctx.isProcessing && <Spinner></Spinner>}
                        </div>
                    </div>
                    <Typography level={"p"} value={description}></Typography>
                    {/* Prints button (and "original available, inquire"), under the description. */}
                    {forSaleText && <div className={"mt-5"}>{forSaleText}</div>}
                    {/* Unavailable shows nothing, unless the artwork has its own note (e.g. "Personal collection"). */}
                    {buyOnline && slug ? (
                        <AvailabilityBox title={title} availability={{ status: "available" }} buy={{ slug, priceCents: buyOnline, currency: sale.currency }} />
                    ) : availability && (availability.status !== "unavailable" || availability.label?.trim()) && (
                        <AvailabilityBox title={title} availability={availability} />
                    )}
                    {/* Sites where every item can be inquired about (e.g. events to book), unless the box above already offers it. */}
                    {theme.itemInquiry && availability?.status !== "available" && (
                        <div className={"mt-5"}>
                            <InquiryButton
                                kind={"item"}
                                title={title}
                                label={labels.inquire}
                                className={`${getButtonType("primary")} font-serif text-[1rem]`}
                            />
                        </div>
                    )}
                    <Spacer height={"20px"}></Spacer>
                    <div>
                        <TabbedContent tabs={tabs}></TabbedContent>
                    </div>
                </div>
            </div>
        </div>
    )
}

/**
 * Price and Available / Sold / Unavailable, from the artwork's availability. When available:
 * Inquire, or (`buy`: the original is sold online) its price and a Buy original button.
 */
function AvailabilityBox({title, availability, buy}: { title: string; availability: Availability; buy?: { slug: string; priceCents: number; currency: string } }) {
    const { labels, currency, locale } = useSite()
    const { status, price, label } = availability
    const shownPrice = buy ? formatPrice(buy.priceCents, buy.currency, locale) : price?.trim() ? withCurrency(price, currency, locale) : ""
    return (
        <div className={"mt-5 space-y-2"}>
        <div className={"flex items-center justify-between gap-4 flex-wrap border border-[var(--color-border)] px-4 py-3"}>
            <div className={"flex items-center gap-4"}>
                {status === "available" && shownPrice && <Typography level={"6"} value={shownPrice} />}
                {status === "available" && (
                    <span className={"font-serif text-[1rem] text-[var(--color-available)]"}>{labels.available}</span>
                )}
                {status === "sold" && (
                    <span className={"font-serif text-[1rem] text-[var(--color-sold)]"}>{labels.sold}</span>
                )}
                {status === "unavailable" && (
                    <Typography secondary level={"6"} value={label ?? ""} />
                )}
            </div>
            {status === "available" && buy && <BuyOriginal slug={buy.slug} />}
            {status === "available" && !buy && (
                <InquiryButton
                    title={title}
                    label={labels.inquire}
                    className={"font-serif text-[1rem] font-bold underline"}
                />
            )}
        </div>
        </div>
    )
}

/** Buy original: opens the Stripe checkout for the painting (or says why it can't). */
function BuyOriginal({slug}: { slug: string }) {
    const { labels } = useSite()
    const [pending, setPending] = useState(false)
    const [problem, setProblem] = useState<string | null>(null)
    const buy = async () => {
        setPending(true)
        setProblem(null)
        try {
            window.location.assign(await startOriginalCheckout(slug))
        } catch (error) {
            setProblem(error instanceof Error && error.message ? error.message : (labels.checkoutError ?? "Checkout couldn't be opened. Please try again."))
            setPending(false)
        }
    }
    return (
        <div className={"flex flex-col items-end gap-1"}>
            <button
                type="button"
                onClick={buy}
                disabled={pending}
                className={"inline-flex h-11 items-center justify-center rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-text)] px-5 font-serif text-[1rem] font-semibold text-[color:var(--color-surface)] transition-opacity hover:opacity-85 disabled:cursor-wait disabled:opacity-60 cursor-pointer"}
            >
                {labels.buyOriginal ?? "Buy original"}
            </button>
            {problem && <p role="alert" className="max-w-[20rem] text-right text-[0.9rem] text-[var(--color-sold)]">{problem}</p>}
        </div>
    )
}

/**
 * [Prints]   (one button: to this painting's default print, else its first on sale; its page lists every size)
 * This item is also available for original, inquire
 */
function ForSaleText({title, prints, originalAvailable, drop}: { title: string; prints: PrintLink[]; originalAvailable: boolean; drop?: { slug: string; title: string } }) {
    const { labels } = useSite()
    // In a drop: "2026 Drop" (its year), else the drop's title; otherwise "Prints".
    const year = drop?.title.match(YEAR)?.[0]
    const buttonLabel = drop ? (labels.artworkDropButton ?? (year ? `${year} Drop` : drop.title)) : (labels.prints ?? "Prints")
    // The default print chosen in the dashboard (unless sold out); otherwise one that can be bought
    // now, then one coming soon, then any (sold out).
    const target = prints.find((p) => p.isDefault && !p.soldOut)
        ?? prints.find((p) => !p.soldOut && !p.comingSoon) ?? prints.find((p) => !p.soldOut) ?? prints[0]
    return (
        // Same size as the tab text below it (rich-text paragraphs), without their bottom margin.
        <div className={`space-y-3 ${getRichFontStyles("p").replace("mb-5", "")}`}>
            {target && (
                <Link
                    to={"/prints/$slug"}
                    params={{ slug: target.slug }}
                    aria-label={`${title}: ${buttonLabel}`}
                    className={"inline-flex h-12 items-center justify-center rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-surface)] px-6 font-serif text-[1rem] font-semibold text-[color:var(--color-text)] transition-colors hover:bg-[color:var(--color-text)] hover:text-[color:var(--color-surface)]"}
                >
                    {buttonLabel}
                </Link>
            )}
            {originalAvailable && (
                <p>
                    {prints.length > 0
                        ? (labels.originalAlsoAvailable ?? "This item is also available for original,")
                        : (labels.originalAvailableNote ?? "This original is available,")}{" "}
                    <InquiryButton
                        title={title}
                        label={(labels.inquire ?? "Inquire").toLowerCase()}
                        className={`${LINK_CLASS} cursor-pointer`}
                    />
                </p>
            )}
        </div>
    )
}
