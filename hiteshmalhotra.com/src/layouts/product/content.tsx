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
import {forSale} from "@/lib/store";
import {getRichFontStyles} from "@/components/typography/richFonts.ts";
import {getButtonType} from "@/components/routerButton/button.ts";
import {useSite} from "@/contexts/site/siteContext.tsx";
import MailingList2 from "@/components/mailingList2";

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
}

// Colours from the site theme (colors.link / colors.linkHover).
const LINK_CLASS ="underline text-[var(--color-link)] hover:text-[var(--color-link-hover)]"

export const Content = ({title, description, image, images = [], tabs, store, prints = [], availability}:ContentProps) => {
    const ctx = useAppState()
    const { labels, currency, theme } = useSite()
    const stacked = theme.productLayout === "stacked"
    const originalAvailable = forSale(store, currency).originalAvailable
    const forSaleText = (prints.length > 0 || originalAvailable)
        ? <ForSaleText title={title} prints={prints} originalAvailable={originalAvailable} />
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
                    {/* The original can't be bought or inquired about (prints may still be). */}
                    {!originalAvailable && availability?.status !== "available" && (
                        <Typography secondary level={"p"} value={labels.originalUnavailable ?? "Original currently unavailable"} />
                    )}
                    {/* Prints button (and "original available, inquire"), under the description. */}
                    {forSaleText && <div className={"mt-5"}>{forSaleText}</div>}
                    {availability && <AvailabilityBox title={title} availability={availability} />}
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

/** Price and Available / Sold / Unavailable (with Inquire when available), from the artwork's availability. */
function AvailabilityBox({title, availability}: { title: string; availability: Availability }) {
    const { labels } = useSite()
    const { status, price, label } = availability
    return (
        <div className={"flex items-center justify-between gap-4 flex-wrap border border-[var(--color-border)] px-4 py-3 mt-5"}>
            <div className={"flex items-center gap-4"}>
                {status === "available" && price && <Typography level={"6"} value={price} />}
                {status === "available" && (
                    <span className={"font-serif text-[1rem] text-[var(--color-available)]"}>{labels.available}</span>
                )}
                {status === "sold" && (
                    <span className={"font-serif text-[1rem] text-[var(--color-sold)]"}>{labels.sold}</span>
                )}
                {status === "unavailable" && (
                    <Typography secondary level={"6"} value={label ?? labels.unavailable} />
                )}
            </div>
            {status === "available" && (
                <InquiryButton
                    title={title}
                    label={labels.inquire}
                    className={"font-serif text-[1rem] font-bold underline"}
                />
            )}
        </div>
    )
}

/**
 * Every print coming soon: "Prints coming soon, join my mailing list…" over the signup, no button.
 * Otherwise:
 * [Prints]   (one button: to this painting's default print, else its first on sale; its page lists every size)
 * This item is also available for original, inquire
 */
function ForSaleText({title, prints, originalAvailable}: { title: string; prints: PrintLink[]; originalAvailable: boolean }) {
    const { labels } = useSite()
    // The default print chosen in the dashboard (unless sold out); otherwise one that can be bought
    // now, then one coming soon, then any (sold out).
    const allComingSoon = prints.length > 0 && prints.every((p) => p.comingSoon)
    const target = allComingSoon ? undefined : prints.find((p) => p.isDefault && !p.soldOut)
        ?? prints.find((p) => !p.soldOut && !p.comingSoon) ?? prints.find((p) => !p.soldOut) ?? prints[0]
    return (
        // Same size as the tab text below it (rich-text paragraphs), without their bottom margin.
        <div className={`space-y-3 ${getRichFontStyles("p").replace("mb-5", "")}`}>
            {allComingSoon && (
                <MailingList2 title={labels.printsComingSoon ?? "Prints coming soon, join my mailing list to get notified"} />
            )}
            {target && (
                <Link
                    to={"/prints/$slug"}
                    params={{ slug: target.slug }}
                    aria-label={`${title}: ${labels.prints ?? "Prints"}`}
                    className={"inline-flex h-12 items-center justify-center rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-surface)] px-6 font-serif text-[1rem] font-semibold text-[color:var(--color-text)] transition-colors hover:bg-[color:var(--color-text)] hover:text-[color:var(--color-surface)]"}
                >
                    {labels.prints ?? "Prints"}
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
