import { createFileRoute, notFound } from '@tanstack/react-router'
import { getDrop, getSite } from "@/lib/content";
import DropLayout from "@/layouts/drop";

// /drops — the newest print drop.
export const Route = createFileRoute('/drops')({
    component: RouteComponent,
    loader: async ({ context }) => {
        const site = await context.queryClient.ensureQueryData({ queryKey: ["site"], queryFn: getSite })
        const newest = site.drops?.[0]
        if (!newest) throw notFound()
        const drop = await context.queryClient.ensureQueryData({ queryKey: ["drop", newest.slug], queryFn: () => getDrop(newest.slug) })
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
