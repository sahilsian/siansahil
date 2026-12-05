import {lazy, Suspense, useEffect, useState} from "react";
import {Link} from "@tanstack/react-router";
import PageLayout from "@/layouts/page";
import type {DropDoc} from "@/lib/api/types.ts";
import "./drop.css";

// Leaflet touches `window`, so the map only loads in the browser.
const DropMap = lazy(() => import("./map.tsx"));

/**
 * A print drop: a giant black-ringed circle holding a map of where each painting was made
 * (a rounded square per painting, linking to it), with the drop's title, e.g. "2026",
 * large beside it on desktop and under it on phones.
 */
const DropLayout = ({drop}: { drop: DropDoc }) => {
    const [browser, setBrowser] = useState(false);
    useEffect(() => setBrowser(true), []);
    const placed = drop.artworks.filter((a): a is typeof a & { location: { lat: number; lng: number } } => !!a.location);
    const unplaced = drop.artworks.filter((a) => !a.location);

    return (
        <PageLayout>
            <section className="flex min-h-[calc(100svh-7rem)] flex-col items-center justify-center gap-8 pb-10 md:flex-row md:gap-14">
                <div className="flex flex-col items-center gap-3">
                    <div
                        className="drop-circle relative aspect-square w-[min(92vw,80svh)] overflow-hidden rounded-full border-[20px] border-black bg-[#f2f0eb] md:w-[min(80svh,66vw)]"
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
                    {placed.length > 0 && (
                        <p className="font-serif text-[0.7rem] text-[var(--color-muted)]">
                            ©{" "}
                            <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer" className="underline">
                                OpenStreetMap
                            </a>{" "}
                            contributors ©{" "}
                            <a href="https://carto.com/attributions" target="_blank" rel="noopener noreferrer" className="underline">
                                CARTO
                            </a>
                        </p>
                    )}
                </div>

                <div className="flex max-w-[22rem] flex-col items-center gap-4 text-center md:items-start md:text-left">
                    <h1 className="font-serif text-[clamp(4.5rem,11vw,11rem)] font-bold leading-[0.85] tracking-tight text-black">{drop.title}</h1>
                    {drop.description && <p className="whitespace-pre-line font-serif text-[1.05rem] md:text-[1.2rem]">{drop.description}</p>}
                    {unplaced.length > 0 && (
                        <ul className="font-serif text-[1rem]">
                            {unplaced.map((a) => (
                                <li key={a.slug}>
                                    <Link to="/products/$slug" params={{slug: a.slug}} className="underline">
                                        {a.title}
                                    </Link>
                                </li>
                            ))}
                        </ul>
                    )}
                </div>
            </section>
        </PageLayout>
    );
};

export default DropLayout;
