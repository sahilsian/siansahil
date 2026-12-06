import { createFileRoute } from '@tanstack/react-router';
import { getDrop, getPage, getSite, toButton, toPageSeo } from "@/lib/content";
import { DropSection } from "@/layouts/drop";
import BlockRenderer from "@/components/renderers/blockRenderer";
import PageBlocks from "@/components/renderers/pageBlocks";
import { pageHead } from "@/lib/seo.ts";

const HOME_SLUG = "home"

export const Route = createFileRoute('/')(
    {
        loader: async ({ context }) => {
            const [page, site] = await Promise.all([
                context.queryClient.ensureQueryData({ queryKey: ['page', HOME_SLUG], queryFn: () => getPage(HOME_SLUG) }),
                context.queryClient.ensureQueryData({ queryKey: ['site'], queryFn: getSite }),
            ])
            // The newest print drop, as the second screen (none: the page is as before).
            const newest = site.drops?.[0]
            const drop = newest
                ? await context.queryClient
                    .ensureQueryData({ queryKey: ['drop', newest.slug], queryFn: () => getDrop(newest.slug) })
                    .catch(() => null)
                : null
            return { page, drop }
        },
        head: ({ loaderData }) => pageHead(loaderData && toPageSeo(loaderData.page.seo)),
        component: HomePage
    }
)

function HomePage() {
    const { page, drop } = Route.useLoaderData();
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
            {drop && (
                <div className={"px-6 lg:px-22"}>
                    <DropSection drop={drop} fullScreen />
                </div>
            )}
            {rest.length > 0 && (
                <div className={"px-6 lg:px-22 pb-22"}>
                    <PageBlocks blocks={rest} colHeight={"screen"} />
                </div>
            )}
        </div>
    )
}
