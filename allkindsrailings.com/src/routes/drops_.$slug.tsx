import { createFileRoute } from '@tanstack/react-router'
import { getDrop, getSite } from "@/lib/content";
import DropLayout from "@/layouts/drop";

// /drops/<slug> — one print drop (e.g. an earlier year). The trailing underscore keeps
// it a page of its own rather than nested inside /drops.
export const Route = createFileRoute('/drops_/$slug')({
    component: RouteComponent,
    loader: async ({ context, params }) => {
        const [drop, site] = await Promise.all([
            context.queryClient.ensureQueryData({ queryKey: ["drop", params.slug], queryFn: () => getDrop(params.slug) }),
            context.queryClient.ensureQueryData({ queryKey: ["site"], queryFn: getSite }),
        ])
        return { drop, siteName: site.name }
    },
    head: ({ loaderData }) => ({
        meta: loaderData ? [{ title: `${loaderData.drop.title} · ${loaderData.siteName}` }] : [],
    }),
})

function RouteComponent() {
    const { drop } = Route.useLoaderData()
    return <DropLayout drop={drop} />
}
