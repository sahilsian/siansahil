import { createFileRoute } from '@tanstack/react-router'
import { getPage, getPrint, getProduct, getSite } from "@/lib/content";
import PrintLayout from "@/layouts/prints/print.tsx";
import { printImage, printListName } from "@/layouts/prints/list.tsx";

// /prints/<slug> — one print, where it's bought. The trailing underscore keeps it
// a page of its own rather than nested inside /prints.
export const Route = createFileRoute('/prints_/$slug')({
    component: RouteComponent,
    loader: async ({ context, params }) => {
        const [print, site, faqPage] = await Promise.all([
            context.queryClient.ensureQueryData({ queryKey: ["print", params.slug], queryFn: () => getPrint(params.slug) }),
            context.queryClient.ensureQueryData({ queryKey: ["site"], queryFn: getSite }),
            // The FAQ page's questions, shown at the bottom. Optional: no FAQ page, no section.
            context.queryClient
                .ensureQueryData({ queryKey: ["page", "faq"], queryFn: () => getPage("faq") })
                .catch(() => null),
        ])
        // The painting's Story / Details tabs, also shown at the bottom (optional too).
        const painting = await context.queryClient
            .ensureQueryData({ queryKey: ["product", print.artwork.slug], queryFn: () => getProduct(print.artwork.slug) })
            .catch(() => null)
        const faqBlock = faqPage?.blocks.find((block) => block.type === "faq")
        return {
            print,
            siteUrl: site.url.replace(/\/+$/, ""),
            tabs: painting?.tabs ?? [],
            faq: faqBlock ? { title: faqPage?.layout?.title ?? "FAQ", block: faqBlock } : null,
        }
    },
    head: ({ loaderData }) => {
        if (!loaderData) return {}
        const { print, siteUrl } = loaderData
        const title = printListName(print)
        const description = `${title}. A print of “${print.artwork.title}”.`
        const image = printImage(print)
        const imageUrl = image ? (image.url.startsWith("http") ? image.url : siteUrl + image.url) : undefined
        return {
            meta: [
                { title },
                { name: "description", content: description },
                { property: 'og:title', content: title },
                { property: 'og:description', content: description },
                ...(imageUrl ? [{ property: 'og:image', content: imageUrl }] : []),
                { property: 'og:url', content: `${siteUrl}/prints/${print.slug}` },
                { property: 'og:type', content: "product" },
                { name: 'twitter:card', content: "summary_large_image" },
            ]
        }
    },
})

function RouteComponent() {
    const { print, tabs, faq } = Route.useLoaderData()
    // Keyed so switching size starts the quantity and photos over.
    return <PrintLayout key={print.slug} print={print} tabs={tabs} faq={faq} />
}
