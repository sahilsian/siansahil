import { useState } from "react";
import Lightbox from "yet-another-react-lightbox";
import Zoom from "yet-another-react-lightbox/plugins/zoom";
import Counter from "yet-another-react-lightbox/plugins/counter";
import "yet-another-react-lightbox/styles.css";
import "yet-another-react-lightbox/plugins/counter.css";
import Image from "@/components/image";
import Typography from "@/components/typography";
import type { GalleryBlock } from "@/lib/api/types.ts";
import { useSite } from "@/contexts/site/siteContext.tsx";

/** How many photos show before "Show more". */
const FIRST = 12;

/**
 * A grid of project photos (square tiles, cropped to fill); tap one to see it full size,
 * and step through the rest. Shows the first dozen, then "Show more".
 */
const ProjectGallery = ({ block }: { block: GalleryBlock }) => {
    const { labels } = useSite();
    const images = block.images ?? [];
    const [shown, setShown] = useState(FIRST);
    const [open, setOpen] = useState<number | null>(null);
    if (images.length === 0) return null;

    return (
        <div className={"flex flex-col gap-6"}>
            {block.title?.trim() && <Typography level={"2"} value={block.title} />}
            <ul className={"grid grid-cols-2 gap-3 md:grid-cols-3 lg:grid-cols-4"}>
                {images.slice(0, shown).map((image, i) => (
                    <li key={`${i}-${image.url}`}>
                        <button
                            type="button"
                            onClick={() => setOpen(i)}
                            className={"block aspect-square w-full overflow-hidden bg-black/5 cursor-zoom-in"}
                            aria-label={labels.enlargeImage ?? `View photo ${i + 1}`}
                        >
                            <Image image={image} className={"h-full w-full transition-transform duration-300 hover:scale-[1.03]"} objectFit={"cover"} objectPosition={"50% 50%"} />
                        </button>
                    </li>
                ))}
            </ul>
            {shown < images.length && (
                <button
                    type="button"
                    onClick={() => setShown((n) => n + FIRST * 2)}
                    className={"self-center rounded-md border-2 border-[color:var(--color-text)] px-6 py-2 font-semibold cursor-pointer transition-colors hover:bg-[color:var(--color-text)] hover:text-[color:var(--color-surface)]"}
                >
                    {labels.showMore ?? "Show more"}
                </button>
            )}
            <Lightbox
                open={open !== null}
                index={open ?? 0}
                close={() => setOpen(null)}
                slides={images.map((image) => ({ src: image.url, width: image.width, height: image.height, alt: image.alternativeText || image.name }))}
                plugins={[Zoom, Counter]}
                zoom={{ maxZoomPixelRatio: 3, scrollToZoom: true }}
                controller={{ closeOnBackdropClick: true }}
            />
        </div>
    );
};

export default ProjectGallery;
