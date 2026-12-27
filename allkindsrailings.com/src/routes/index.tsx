import { createFileRoute } from '@tanstack/react-router';
import { getPage, toButton, toPageSeo } from "@/lib/content";
import CoverHero from "@/layouts/cover";
import BlockRenderer from "@/components/renderers/blockRenderer";
import PageBlocks from "@/components/renderers/pageBlocks";
import { pageHead } from "@/lib/seo.ts";

const HOME_SLUG = "home"

export const Route = createFileRoute('/')(
    {
        loader: async ({ context }) => {
            const page = await context.queryClient.ensureQueryData({ queryKey: ['page', HOME_SLUG], queryFn: () => getPage(HOME_SLUG) })
            return { page }
        },
        head: ({ loaderData }) => pageHead(loaderData && toPageSeo(loaderData.page.seo)),
        component: HomePage
    }
)

function HomePage() {
    const { page } = Route.useLoaderData();
    // Map server blocks onto the BlockRenderer's existing block props.
    const blocks = page.blocks.flatMap((block, i) =>
        block.type === "hero"
            ? [{
                id: i,
                variation: { variation: "hero" },
                title: block.title,
                description: block.description,
                primary: toButton(block.primary, 1),
                secondary: toButton(block.secondary, 2),
                hero_image: block.heroImage,
                hero_video: block.heroVideo,
                profile_image: block.profileImage,
            }]
            : []
    )
    // Everything after the hero (e.g. stacked Col sections), full height by default.
    const rest = page.blocks.filter((block) => block.type !== "hero")
    return (
        <div>
            <BlockRenderer blocks={blocks} />
            {/* The cover picture, when one is set in the dashboard: the screen after the intro. */}
            {page.cover && <CoverHero cover={page.cover} />}
            {rest.length > 0 && (
                <div className={"px-6 lg:px-22 pb-22"}>
                    <PageBlocks blocks={rest} colHeight={"screen"} forms={page.included?.forms ?? {}} />
                </div>
            )}
        </div>
    )
}
