import {lazy, Suspense, useEffect, useState} from "react";
import {Link} from "@tanstack/react-router";
import PageLayout from "@/layouts/page";
import Image from "@/components/image";
import type {DropDoc} from "@/lib/api/types.ts";
import "./drop.css";

// Leaflet touches `window`, so the map only loads in the browser.
const DropMap = lazy(() => import("./map.tsx"));

/**
 * A print drop: a giant black-ringed circle holding a map of where each painting was made
 * (a rounded square per painting, linking to it), with the drop's title, e.g. "2026",
 * beside it on desktop and under it on phones. Its own page, and the home page's second
 * screen.
 */
export const DropSection = ({drop, fullScreen = false}: { drop: DropDoc; fullScreen?: boolean }) => {
    const [browser, setBrowser] = useState(false);
    useEffect(() => setBrowser(true), []);
    const placed = drop.artworks.filter((a): a is typeof a & { location: { lat: number; lng: number } } => !!a.location);

    return (
            <section className={`flex ${fullScreen ? "min-h-svh py-12" : "min-h-[calc(100svh-7rem)]"} flex-col items-center justify-center gap-8 pb-10 md:flex-row md:gap-14`}>
                <div className="flex flex-col items-center gap-3">
                    <div
                        className="drop-circle relative aspect-square w-[min(92vw,80svh)] overflow-hidden rounded-full border-[15px] md:border-[20px] border-black bg-[#f2f0eb] md:w-[min(80svh,66vw)]"
                        role="region"
                        aria-label={`Map of the paintings in ${drop.title}`}
                    >
                        {placed.length === 0 ? (
                            <p className="flex h-full items-center justify-center p-12 text-center font-serif text-[1.1rem]">
                                The map appears once the paintings have locations.
                            </p>
                        ) : browser ? (
                            <Suspense fallback={null}>
                                <DropMap pieces={placed} />
                            </Suspense>
                        ) : null}
                    </div>
                    {/* The map's credit line is in the footer (see layouts/drop/credit.tsx). */}
                </div>

                <div className="flex max-w-[30rem] flex-col items-center gap-4 text-center md:items-start md:text-left">
                    <h1 className="font-serif text-[36px] md:text-[64px] font-bold leading-[1.05] tracking-tight text-black">{drop.title}</h1>
                    {drop.description && <p className="whitespace-pre-line font-serif text-[1.05rem] md:text-[1.2rem]">{drop.description}</p>}
                    {/* Every painting in the drop, small: each opens its page. */}
                    {drop.artworks.length > 0 && (
                        <ul className="mt-2 flex flex-wrap justify-center gap-3 md:justify-start" aria-label={`Paintings in ${drop.title}`}>
                            {drop.artworks.map((a) => (
                                <li key={a.slug}>
                                    <Link
                                        to="/products/$slug"
                                        params={{slug: a.slug}}
                                        title={a.title}
                                        aria-label={a.title}
                                        className="drop-thumb block size-14 overflow-hidden rounded-xl border-[3px] border-white bg-[#e8e4dc] md:size-16"
                                    >
                                        {a.image && (
                                            <Image
                                                image={{...a.image, name: a.title}}
                                                width={400}
                                                className="h-full w-full"
                                                objectFit="cover"
                                                objectPosition="50% 50%"
                                            />
                                        )}
                                    </Link>
                                </li>
                            ))}
                        </ul>
                    )}
                </div>
            </section>
    );
};

/** /drops: the drop on its own page. */
const DropLayout = ({drop}: { drop: DropDoc }) => (
    <PageLayout plain>
        <DropSection drop={drop} />
    </PageLayout>
);

export default DropLayout;
