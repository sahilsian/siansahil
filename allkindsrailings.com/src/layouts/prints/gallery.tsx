import {useState} from "react";
import Lightbox from "yet-another-react-lightbox";
import Zoom from "yet-another-react-lightbox/plugins/zoom";
import Counter from "yet-another-react-lightbox/plugins/counter";
import "yet-another-react-lightbox/styles.css";
import "yet-another-react-lightbox/plugins/counter.css";
import Image, {type StrapiImage} from "@/components/image";
import {useSite} from "@/contexts/site/siteContext.tsx";

export const ARROW_CLASS =
    "absolute top-1/2 -translate-y-1/2 z-10 flex size-12 items-center justify-center rounded-full " +
    "bg-[color:var(--color-text)] text-[color:var(--color-surface)] shadow-[0_2px_8px_rgba(0,0,0,0.3)] transition-opacity cursor-pointer " +
    "hover:opacity-80 focus-visible:outline-2 focus-visible:outline-offset-2 " +
    "disabled:cursor-default disabled:opacity-40 disabled:hover:opacity-40"

export const Chevron = ({direction}: {direction: "left" | "right"}) => (
    <svg viewBox="0 0 24 24" className="size-6" fill="none" stroke="currentColor" strokeWidth="2.25" aria-hidden>
        <path d={direction === "left" ? "M15 5l-7 7 7 7" : "M9 5l7 7-7 7"} strokeLinecap="round" strokeLinejoin="round" />
    </svg>
)

/**
 * The print page's photo column: one photo filling the column, arrows on the left and
 * right to step through the others, and a click to open it full screen with zoom.
 */
const PrintGallery = ({images}: {images: StrapiImage[]}) => {
    const {labels} = useSite();
    const [index, setIndex] = useState(0);
    const [lightboxOpen, setLightboxOpen] = useState(false);
    if (images.length === 0) return <div className="h-full w-full bg-black/5" />;

    const many = images.length > 1;
    const step = (by: number) => setIndex((i) => (i + by + images.length) % images.length);
    const current = images[index] ?? images[0];

    return (
        <div className="relative h-full w-full overflow-hidden bg-black/5">
            <button
                type="button"
                onClick={() => setLightboxOpen(true)}
                className="block h-full w-full cursor-zoom-in"
                aria-label={labels.enlargeImage}
            >
                <Image image={current} width={2000} className="h-full w-full" objectFit="cover" objectPosition="50% 50%" />
            </button>

            {/* Always shown; greyed out when there's only one photo to show. */}
            <button type="button" onClick={() => step(-1)} disabled={!many} className={`${ARROW_CLASS} left-4 md:left-6`} aria-label={labels.previousImage ?? "Previous image"}>
                <Chevron direction="left" />
            </button>
            <button type="button" onClick={() => step(1)} disabled={!many} className={`${ARROW_CLASS} right-4 md:right-6`} aria-label={labels.nextImage ?? "Next image"}>
                <Chevron direction="right" />
            </button>
            {many && (
                <>
                    <p className="absolute bottom-4 left-1/2 -translate-x-1/2 rounded-full bg-[color:var(--color-text)] px-3 py-1 font-serif text-[0.85rem] text-[color:var(--color-surface)] tabular-nums" aria-live="polite">
                        {index + 1} / {images.length}
                    </p>
                </>
            )}

            <Lightbox
                open={lightboxOpen}
                index={index}
                close={() => setLightboxOpen(false)}
                // Keep the column on whatever photo was last viewed full screen.
                on={{ view: ({index: viewed}) => { if (lightboxOpen) setIndex(viewed) } }}
                slides={images.map((image) => ({
                    src: image.url,
                    width: image.width,
                    height: image.height,
                    alt: image.alternativeText || image.name,
                }))}
                plugins={many ? [Zoom, Counter] : [Zoom]}
                zoom={{ maxZoomPixelRatio: 3, scrollToZoom: true }}
                carousel={{ finite: !many }}
                render={many ? undefined : { buttonPrev: () => null, buttonNext: () => null }}
                controller={{ closeOnBackdropClick: true }}
            />
        </div>
    );
};

export default PrintGallery;
