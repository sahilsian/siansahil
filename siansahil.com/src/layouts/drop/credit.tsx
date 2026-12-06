import {useRouterState} from "@tanstack/react-router";
import {useSite} from "@/contexts/site/siteContext.tsx";

/** The map provider's key, if the site has one (then the map is CARTO's). */
export const HAS_CARTO = Boolean(((import.meta as any).env?.VITE_CARTO_KEY as string | undefined)?.trim());

/**
 * The Drops map's required credit line, in the footer of the pages with a map: Drops
 * pages, and the home page when it shows the newest drop.
 */
export default function MapCredit() {
    const site = useSite();
    const path = useRouterState({select: (s) => s.location.pathname});
    const hasMap = path.startsWith("/drops") || (path === "/" && (site.drops?.length ?? 0) > 0);
    if (!hasMap) return null;
    return (
        <p className="px-6 pb-8 font-serif text-[0.75rem] text-[var(--color-muted)] lg:px-22">
            ©{" "}
            <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer" className="underline">
                OpenStreetMap
            </a>{" "}
            contributors
            {HAS_CARTO && (
                <>
                    {" "}©{" "}
                    <a href="https://carto.com/attribution/" target="_blank" rel="noopener noreferrer" className="underline">
                        CARTO
                    </a>
                </>
            )}
        </p>
    );
}
