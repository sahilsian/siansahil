import {useEffect, useRef, useState} from "react";
import {useNavigate} from "@tanstack/react-router";
import "leaflet/dist/leaflet.css";
import type {Map as LeafletMap, ZoomAnimEvent} from "leaflet";
import type {DropDoc} from "@/lib/api/types.ts";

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
 */
export default function DropMap({pieces}: { pieces: Piece[] }) {
    const holder = useRef<HTMLDivElement>(null);
    const navigate = useNavigate();
    const [failed, setFailed] = useState(false);

    useEffect(() => {
        const el = holder.current;
        if (!el || pieces.length === 0) return;
        let map: LeafletMap | null = null;
        let cancelled = false;

        (async () => {
            const L = (await import("leaflet")).default;
            if (cancelled) return;
            const diameter = el.clientWidth;
            // The visible part of the map is a circle: keep the paintings inside it.
            const inset = Math.round(diameter * 0.18);
            const base = Math.round(Math.min(120, Math.max(56, diameter * 0.12)));

            map = L.map(el, {
                zoomControl: false,
                attributionControl: false,
                zoomSnap: 0.25,
                zoomDelta: 0.5,
                wheelPxPerZoomLevel: 120,
                maxBoundsViscosity: 1,
            });
            L.tileLayer("https://{s}.basemaps.cartocdn.com/light_all/{z}/{x}/{y}{r}.png", {
                subdomains: "abcd",
                maxZoom: 19,
            }).addTo(map);

            for (const group of groupByPlace(pieces)) {
                const tiles = group
                    .map((p) => {
                        const img = p.image
                            ? `<img src="${escapeHtml(p.image.url)}" alt="" loading="lazy" decoding="async">`
                            : "";
                        return `<a class="drop-tile" href="/products/${encodeURIComponent(p.slug)}" data-slug="${escapeHtml(p.slug)}" title="${escapeHtml(p.title)}" aria-label="${escapeHtml(p.title)}">${img}</a>`;
                    })
                    .join("");
                const icon = L.divIcon({className: "drop-marker", html: `<div class="drop-group">${tiles}</div>`, iconSize: [0, 0]});
                const marker = L.marker([group[0].location.lat, group[0].location.lng], {icon, keyboard: false}).addTo(map);
                marker.on("click", (e) => {
                    const tile = (e.originalEvent.target as HTMLElement | null)?.closest<HTMLAnchorElement>("a[data-slug]");
                    const slug = tile?.dataset.slug;
                    if (!slug) return;
                    e.originalEvent.preventDefault();
                    navigate({to: "/products/$slug", params: {slug}});
                });
            }

            const points = pieces.map((p) => L.latLng(p.location.lat, p.location.lng));
            const bounds = L.latLngBounds(points);
            if (points.length === 1 || bounds.getNorthEast().equals(bounds.getSouthWest())) {
                map.setView(points[0], 14);
            } else {
                map.fitBounds(bounds, {padding: [inset + base / 2, inset + base / 2]});
            }
            // No further out than "every painting in view", and no wandering off.
            const floor = map.getZoom();
            map.setMinZoom(floor);
            map.setMaxBounds(map.getBounds().pad(0.15));

            // Squares: their size at the opening zoom, ~18% bigger per level in, at most 2.2×.
            const sizeAt = (zoom: number) => Math.round(base * Math.min(2.2, Math.max(1, Math.pow(1.18, zoom - floor))));
            el.style.setProperty("--drop-tile", `${sizeAt(floor)}px`);
            map.on("zoomanim", (e: ZoomAnimEvent) => el.style.setProperty("--drop-tile", `${sizeAt(e.zoom)}px`));
            map.on("zoomend", () => map && el.style.setProperty("--drop-tile", `${sizeAt(map.getZoom())}px`));
        })().catch(() => !cancelled && setFailed(true));

        return () => {
            cancelled = true;
            map?.remove();
        };
    }, [pieces, navigate]);

    return (
        <>
            <div ref={holder} className="drop-map h-full w-full bg-[#f2f0eb]" />
            {failed && (
                <p className="absolute inset-0 flex items-center justify-center p-10 text-center font-serif">The map couldn't be loaded.</p>
            )}
        </>
    );
}
