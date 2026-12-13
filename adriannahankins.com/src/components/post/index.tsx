import {Link} from "@tanstack/react-router";
import Image, { StrapiImage } from "@/components/image";
import Typography from "@/components/typography";
import {RouterInjectedProps} from "@/decorators/withRouter";
import type {ArtworkStore, Availability} from "@/lib/api/types.ts";
import {cardStatusLabel, forSale} from "@/lib/store";
import {useSite} from "@/contexts/site/siteContext.tsx";

interface PostProps {
    title: string;
    image: StrapiImage;
    slug: string;
    clickable: boolean;
    disabled?: boolean
    // Cards per row on laptop+ (lg); widths subtract the gap-6 (1.5rem) gaps.
    columns?: 3 | 4
    store?: ArtworkStore
    availability?: Availability
    /** Set when a print of this painting can be bought: the card shows "Prints Available" linking to it. */
    printSlug?: string
    /** Leave out the price / sold line (the Prints page, where cards open prints). */
    hideStatus?: boolean
    /** Shown to the right of the title: e.g. "From $40" (the Prints page). */
    fromPrice?: string
}

// Square card: the image fills whatever height the title row leaves.
const Post =
    ({ disabled, clickable, slug, title, image, goToPost, store, availability, printSlug, hideStatus, fromPrice}: PostProps & RouterInjectedProps
    ) => {
    const handleClick = () => {
        if (clickable) {
            goToPost(slug);
        }
    };

    // Price / Sold / Unavailable under the title, when the site shows it (theme.galleryStatus).
    const site = useSite();
    const status = !hideStatus && site.theme.galleryStatus !== false
        ? cardStatusLabel(forSale(store, site.currency), availability, site.labels)
        : null;

    return (
        <div
            onClick={handleClick}
            // Fills its grid cell (the collection list sets 1/2/3-or-4 columns).
            className={`
                w-full min-w-0
                aspect-square flex flex-col gap-4
                ${disabled ? "bg-[var(--color-disabled)] text-[var(--color-muted)]" : ""}
                ${clickable ? "cursor-pointer" : ""}
            `}
        >
            <Image image={image} width={1000} className={'w-full flex-1 min-h-0 object-cover object-top'} />
            {/* Same height on every card (button or not), so the images line up across a row. */}
            <div className={"flex min-h-[2.25rem] items-start justify-between gap-3"}>
                <div className={"min-w-0"}>
                    <Typography underline level={"4"} value={title} />
                    {status && <Typography secondary level={"small"} value={status} />}
                </div>
                {fromPrice && (
                    <span className={"shrink-0 pt-[0.125rem]"}>
                        <Typography secondary level={"small"} value={fromPrice} />
                    </span>
                )}
                {printSlug && (
                    <Link
                        to={"/prints/$slug"}
                        params={{ slug: printSlug }}
                        // The card itself opens the painting; this goes to the print.
                        onClick={(e) => e.stopPropagation()}
                        className={"shrink-0 rounded-md border-2 border-[color:var(--color-text)] px-3 py-1 font-serif text-[0.85rem] font-semibold text-[color:var(--color-text)] transition-colors hover:bg-[color:var(--color-text)] hover:text-[color:var(--color-surface)]"}
                    >
                        {site.labels.printsAvailable ?? "Prints Available"}
                    </Link>
                )}
            </div>
        </div>
    );
};

export default Post;
