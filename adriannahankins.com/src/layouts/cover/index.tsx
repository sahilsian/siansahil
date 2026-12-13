import {useEffect, useState} from "react";
import {Link} from "@tanstack/react-router";
import Image from "@/components/image";
import type {PageCover} from "@/lib/api/types.ts";
import {useSite} from "@/contexts/site/siteContext.tsx";
import {ARROW_CLASS, Chevron} from "@/layouts/prints/gallery.tsx";

/** How long each picture shows before the next. */
const INTERVAL_MS = 3000;

/** The cover's pictures (older covers had a single `image`). */
const coverImages = (cover: PageCover) => cover.images ?? (cover.image ? [cover.image] : []);

/**
 * The home page's cover, below the intro: pictures filling the whole screen (cropped to
 * fit) that take turns every 3 seconds, fading from one to the next, with arrows on each
 * side like the print page's, and a black button in the middle. The whole cover (any
 * picture, or the button) is one link to the prints page; only the arrows don't follow it. Using an arrow restarts
 * the 3 seconds; it holds still for visitors who ask for reduced motion. The pictures and
 * the button's words are set in the dashboard.
 */
const CoverHero = ({cover}: { cover: PageCover }) => {
    const {labels} = useSite();
    const images = coverImages(cover);
    const [index, setIndex] = useState(0);
    // Bumped by the arrows, so the 3 seconds start again after a manual step.
    const [nudge, setNudge] = useState(0);
    const many = images.length > 1;

    useEffect(() => {
        if (!many || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
        const timer = window.setInterval(() => setIndex((i) => (i + 1) % images.length), INTERVAL_MS);
        return () => window.clearInterval(timer);
    }, [many, images.length, nudge]);

    if (images.length === 0) return null;
    const step = (by: number) => {
        setIndex((i) => (i + by + images.length) % images.length);
        setNudge((n) => n + 1);
    };

    return (
        <section
            className={"relative h-svh w-full overflow-hidden bg-black"}
            aria-roledescription="carousel"
        >
            {/* The whole cover is one link to the prints page: pictures and button alike. */}
            <Link
                to={cover.to || "/prints"}
                className={"group absolute inset-0 block cursor-pointer focus-visible:outline-none"}
                aria-label={cover.label || "Shop my latest print drop"}
            >
                {images.map((image, i) => (
                    <div
                        key={`${i}-${image.url}`}
                        className={`absolute inset-0 transition-opacity duration-700 ease-in-out ${i === index ? "opacity-100" : "opacity-0"}`}
                        aria-hidden
                    >
                        <Image image={image} width={2000} className={"h-full w-full"} objectFit={"cover"} objectPosition={"50% 50%"} />
                    </div>
                ))}
                <span className={"absolute inset-0 flex items-center justify-center px-20"}>
                    <span
                        className={"rounded-md bg-black px-8 py-4 text-center font-serif text-[1.125rem] text-white shadow-[0_6px_24px_rgba(0,0,0,0.35)] transition-colors duration-200 group-hover:bg-neutral-800 group-focus-visible:outline-2 group-focus-visible:outline-offset-4 group-focus-visible:outline-white"}
                    >
                        {cover.label || "Shop my latest print drop"}
                    </span>
                </span>
            </Link>

            {/* The arrows sit above the link, so they step through the pictures instead. */}
            {many && (
                <>
                    <button type="button" onClick={() => step(-1)} className={`${ARROW_CLASS} left-4 md:left-6`} aria-label={labels.previousImage ?? "Previous image"}>
                        <Chevron direction="left" />
                    </button>
                    <button type="button" onClick={() => step(1)} className={`${ARROW_CLASS} right-4 md:right-6`} aria-label={labels.nextImage ?? "Next image"}>
                        <Chevron direction="right" />
                    </button>
                </>
            )}
        </section>
    );
};

export default CoverHero;
