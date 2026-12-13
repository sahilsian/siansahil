import {Link} from "@tanstack/react-router";
import Image from "@/components/image";
import type {PageCover} from "@/lib/api/types.ts";

/**
 * The home page's cover, below the intro: one picture filling the whole screen (cropped to fit), with a
 * black button in the middle. The picture and the button's words are set in the dashboard.
 */
const CoverHero = ({cover}: { cover: PageCover }) => (
    <section className={"relative h-svh w-full overflow-hidden bg-black"}>
        <Image
            image={cover.image}
            width={2000}
            className={"absolute inset-0 h-full w-full"}
            objectFit={"cover"}
            objectPosition={"50% 50%"}
        />
        <div className={"absolute inset-0 flex items-center justify-center px-6"}>
            <Link
                to={cover.to || "/prints"}
                className={"rounded-md bg-black px-8 py-4 text-center font-serif text-[1.125rem] text-white shadow-[0_6px_24px_rgba(0,0,0,0.35)] transition-colors duration-200 hover:bg-neutral-800 focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-white"}
            >
                {cover.label || "Shop my latest print drop"}
            </Link>
        </div>
    </section>
);

export default CoverHero;
