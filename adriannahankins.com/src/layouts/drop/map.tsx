import {useEffect, useRef, useState} from "react";
import {useNavigate} from "@tanstack/react-router";
import "leaflet/dist/leaflet.css";
import type {Map as LeafletMap, ZoomAnimEvent} from "leaflet";
import type {DropDoc} from "@/lib/api/types.ts";
import {sizedImageUrl} from "@/lib/api/client.ts";

/** CARTO basemaps key (public: it's in every tile address, so restrict it to the site's domain). */
export const CARTO_KEY = ((import.meta as any).env?.VITE_CARTO_KEY as string | undefined)?.trim() || "";

type Piece = DropDoc["artworks"][number] & { location: { lat: number; lng: number } };

/** Pieces painted at the same spot (to ~10 m) share one marker, side by side. */
function groupByPlace(pieces: Piece[]): Piece[][] {
    const groups = new Map<string, Piece[]>();
    for (const piece of pieces) {
        const key = `${piece.location.lat.toFixed(4)},${piece.location.lng.toFixed(4)}`;
        groups.set(key, [...(groups.get(key) ?? []), piece]);
    }
    return [...groups.values()];
}

const escapeHtml = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/**
 * The drop's paintings on a map, filling the round frame it sits in. It opens zoomed to
 * show every painting, and can't zoom out or pan past that. The painting squares grow a
 * little as you zoom in and shrink back as you zoom out; clicking one opens the painting.
 *
 * The map is built once per set of paintings (not on every render), and fits itself again
 * once the page has fully loaded and whenever the circle changes size.
 */
export default function DropMap({pieces}: { pieces: Piece[] }) {
    const holder = useRef<HTMLDivElement>(null);
    const navigate = useNavigate();
    const navigateRef = useRef(navigate);
    navigateRef.current = navigate;
    const piecesRef = useRef(pieces);
    piecesRef.current = pieces;
    const [failed, setFailed] = useState(false);
    // Rebuild only when the paintings themselves change.
    const signature = JSON.stringify(pieces.map((p) => [p.slug, p.location.lat, p.location.lng, p.image?.url ?? ""]));

    useEffect(() => {
        const el = holder.current;
        const list = piecesRef.current;
        if (!el || list.length === 0) return;
        let map: LeafletMap | null = null;
        let cancelled = false;
        const cleanups: (() => void)[] = [];

        (async () => {
            const L = (await import("leaflet")).default;
            if (cancelled) return;

            map = L.map(el, {
                zoomControl: false,
                attributionControl: false,
                zoomSnap: 0.25,
                zoomDelta: 0.5,
                wheelPxPerZoomLevel: 120,
                maxBoundsViscosity: 1,
            });
            // CARTO's light map when the site has a key (VITE_CARTO_KEY, locked to the site's
            // domain in CARTO's dashboard); else OpenStreetMap's own tiles, toned grey in drop.css.
            if (CARTO_KEY) {
                L.tileLayer(`https://basemaps.cartocdn.com/rastertiles/light_all/{z}/{x}/{y}{r}.png?key=${encodeURIComponent(CARTO_KEY)}`, {
                    maxNativeZoom: 18,
                    maxZoom: 20,
                }).addTo(map);
            } else {
                L.tileLayer("https://tile.openstreetmap.org/{z}/{x}/{y}.png", {maxZoom: 19, className: "drop-tiles"}).addTo(map);
            }

            // Each painting's picture, loaded once: its small copy, else the original if the
            // copy can't be had. Squares show a soft placeholder until theirs is ready.
            const photos = new Map<string, Promise<string>>();
            for (const p of list) {
                if (!p.image) continue;
                const sized = sizedImageUrl(p.image.url, 400);
                const original = p.image.url;
                photos.set(p.slug, new Promise((resolve) => {
                    const img = new Image();
                    img.onload = () => resolve(sized);
                    img.onerror = () => {
                        const fallback = new Image();
                        fallback.onload = () => resolve(original);
                        fallback.onerror = () => resolve("");
                        fallback.src = original;
                    };
                    img.src = sized;
                }));
            }
            /** Put the pictures into a marker's squares (its HTML exists once it's on the map). */
            const paint = (element: HTMLElement | undefined) => {
                element?.querySelectorAll<HTMLElement>("a.drop-tile[data-slug]").forEach((tile) => {
                    photos.get(tile.dataset.slug ?? "")?.then((url) => {
                        if (!url || cancelled) return;
                        // A painting is its square's background, "cover": always cropped to fill it.
                        tile.style.backgroundImage = `url("${url.replace(/"/g, "%22")}")`;
                        tile.classList.add("is-loaded");
                    });
                });
            };

            for (const group of groupByPlace(list)) {
                const tiles = group
                    .map((p) => `<a class="drop-tile" href="/products/${encodeURIComponent(p.slug)}" data-slug="${escapeHtml(p.slug)}" title="${escapeHtml(p.title)}" aria-label="${escapeHtml(p.title)}"></a>`)
                    .join("");
                const icon = L.divIcon({className: "drop-marker", html: `<div class="drop-group">${tiles}</div>`, iconSize: [0, 0]});
                const marker = L.marker([group[0].location.lat, group[0].location.lng], {icon, keyboard: false});
                marker.on("add", () => paint(marker.getElement()));
                marker.addTo(map);
                marker.on("click", (e) => {
                    const tile = (e.originalEvent.target as HTMLElement | null)?.closest<HTMLAnchorElement>("a[data-slug]");
                    const slug = tile?.dataset.slug;
                    if (!slug) return;
                    e.originalEvent.preventDefault();
                    navigateRef.current({to: "/products/$slug", params: {slug}});
                });
            }

            const points = list.map((p) => L.latLng(p.location.lat, p.location.lng));
            const bounds = L.latLngBounds(points);
            let floor = 0;
            let base = 80;
            const sizeAt = (zoom: number) => Math.round(base * Math.min(2.2, Math.max(1, Math.pow(1.18, zoom - floor))));
            const setTile = (zoom: number) => el.style.setProperty("--drop-tile", `${sizeAt(zoom)}px`);

            /** Fit every painting inside the circle as it is now, and lock the view there. */
            const fit = () => {
                if (!map || cancelled) return;
                const diameter = el.clientWidth;
                if (diameter < 50) {
                    // Not laid out yet: show the paintings at a provisional zoom for now; the
                    // size watcher below fits them properly once the circle has its size.
                    if (!(map as unknown as { _loaded?: boolean })._loaded) map.setView(bounds.getCenter(), 12, {animate: false});
                    return;
                }
                map.invalidateSize({animate: false});
                // The visible part of the map is a circle: keep the paintings inside it.
                const inset = Math.round(diameter * 0.18);
                base = Math.round(Math.min(120, Math.max(56, diameter * 0.12)));
                map.setMinZoom(0);
                // Clear the old limits before measuring again (Leaflet takes null for "none").
                (map as unknown as { setMaxBounds: (b: null) => void }).setMaxBounds(null);
                if (points.length === 1 || bounds.getNorthEast().equals(bounds.getSouthWest())) {
                    map.setView(points[0], 14, {animate: false});
                } else {
                    map.fitBounds(bounds, {padding: [inset + base / 2, inset + base / 2], animate: false});
                }
                // No further out than "every painting in view", and no wandering off.
                floor = map.getZoom();
                map.setMinZoom(floor);
                map.setMaxBounds(map.getBounds().pad(0.15));
                setTile(floor);
            };

            // Squares: their size at the opening zoom, ~18% bigger per level in, at most 2.2×.
            map.on("zoomanim", (e: ZoomAnimEvent) => setTile(e.zoom));
            map.on("zoomend", () => map && setTile(map.getZoom()));

            fit();
            // Once more when the page has fully loaded (fonts, styles and layout settled)…
            if (document.readyState === "complete") {
                const t = window.setTimeout(fit, 150);
                cleanups.push(() => window.clearTimeout(t));
            } else {
                const onLoad = () => fit();
                window.addEventListener("load", onLoad, {once: true});
                cleanups.push(() => window.removeEventListener("load", onLoad));
            }
            // …and whenever the circle changes size (rotation, window resize).
            let lastWidth = el.clientWidth;
            const resize = new ResizeObserver(() => {
                if (Math.abs(el.clientWidth - lastWidth) < 2) return;
                lastWidth = el.clientWidth;
                fit();
            });
            resize.observe(el);
            cleanups.push(() => resize.disconnect());
        })().catch(() => !cancelled && setFailed(true));

        return () => {
            cancelled = true;
            cleanups.forEach((stop) => stop());
            map?.remove();
        };
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [signature]);

    return (
        <>
            <div ref={holder} className="drop-map h-full w-full bg-[#f2f0eb]" />
            {failed && (
                <p className="absolute inset-0 flex items-center justify-center p-10 text-center font-serif">The map couldn't be loaded.</p>
            )}
        </>
    );
}
