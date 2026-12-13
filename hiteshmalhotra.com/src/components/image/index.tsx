import { useEffect, useRef } from "react";
import { sizedImageUrl } from "@/lib/api/client.ts";
export interface StrapiImage {
    url: string;
    width: number;
    height: number;
    alternativeText?: string | null;
    caption?: string | null;
    name: string;
}

interface ImageProps {
    image: StrapiImage;
    className?: string;
    objectFit?: "cover" | "contain" | "fill" | "none" | "scale-down";
    objectPosition?: "top" | "right" | "bottom" | "left" | `${number}% ${number}%`;
    /**
     * Load a smaller copy about this wide (artwork and print photos only; see
     * sizedImageUrl). Falls back to the original if the copy can't be loaded.
     */
    width?: number;
}

const toImageProps = (img: StrapiImage) => {
    return {
        src: img.url,
        width: img.width,
        height: img.height,
        alt: img.alternativeText || img.caption || img.name,
    };
};

const Image = ({
                   image,
                   objectFit = "cover",
                   objectPosition = "top",
                   className = "IMG",
                   width
               }: ImageProps) => {

    const props = toImageProps(image);
    const src = width ? sizedImageUrl(image.url, width) : image.url;
    const ref = useRef<HTMLImageElement>(null);
    // A server-rendered picture can fail before the page's scripts are running, and then
    // onError below never hears of it: check once they are, and fall back to the original.
    useEffect(() => {
        const img = ref.current;
        if (img && width && img.complete && img.naturalWidth === 0) img.src = image.url;
    }, [image.url, width]);
    return (
        <img
            ref={ref}
            className={className}
            style={{ objectFit, objectPosition }}
            {...props}
            src={src}
            decoding="async"
            onError={(e) => {
                // The small copy failed: show the original instead (once).
                if (e.currentTarget.src !== new URL(image.url, window.location.href).href) e.currentTarget.src = image.url;
            }}
        />
    );
};

export default Image;