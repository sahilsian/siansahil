import { createFileRoute } from '@tanstack/react-router'
import {
    getCollection,
    getCollectionSummaries,
    getPage,
    getSite,
    toCollectionCategories,
    toListItem,
    toPageSeo,
} from "@/lib/content";
import CollectionRenderer from "@/components/renderers/collectionRenderer";
import { formatPrice } from "@/lib/store";
import { pageHead } from "@/lib/seo.ts";

// The gallery page's document says which collection is shown by default.
const GALLERY_PAGE = "products"
// This page's own document: its heading, line and search-engine text.
const PAGE_SLUG = "prints"

/**
 * /prints — the gallery, but only paintings with prints, and each card opens the
 * painting's print page (sizes, price, quantity) instead of the painting.
 */
export const Route = createFileRoute('/prints')({
    validateSearch: (search: Record<string, unknown>) => ({
        title: search.title ? String(search.title) : undefined,
        collection: search.collection ? String(search.collection) : undefined,
    }),
    component: RouteComponent,
    loaderDeps: ({ search: { title, collection } }) => ({ title, collection }),
    loader: async ({ context, deps: { title, collection } }) => {
        const [gallery, page, site] = await Promise.all([
            context.queryClient.ensureQueryData({ queryKey: ["page", GALLERY_PAGE], queryFn: () => getPage(GALLERY_PAGE) }),
            // Optional: without a prints page document the page still works, titled "Prints".
            context.queryClient.ensureQueryData({ queryKey: ["page", PAGE_SLUG], queryFn: () => getPage(PAGE_SLUG) }).catch(() => null),
            context.queryClient.ensureQueryData({ queryKey: ["site"], queryFn: getSite }),
        ])
        const from = site.labels.printCardFrom ?? "From"
        const block = gallery.blocks.find((b) => b.type === "collection")
        const collectionId = collection ?? (block?.type === "collection" ? block.defaultCollection : undefined)
        if (!collectionId) throw new Error(`Page '${GALLERY_PAGE}' has no collection block`)

        const [summaries, current] = await Promise.all([
            context.queryClient.ensureQueryData({ queryKey: ["collections"], queryFn: getCollectionSummaries }),
            context.queryClient.fetchQuery({
                queryKey: ["collection", collectionId, title ?? ""],
                queryFn: () => getCollection(collectionId, title),
            }),
        ])

        // Only paintings with a print; the card goes to that print (/prints/<print>).
        const items = current.products
            .filter((product) => product.printPageSlug)
            .map((product) => ({
                ...toListItem(product),
                slug: product.printPageSlug!,
                printsAvailable: false,
                hideStatus: true,
                // "From $40": its cheapest print.
                fromPrice: product.printFromCents != null
                    ? `${from} ${formatPrice(product.printFromCents, (product.printCurrency || site.currency || "CAD").toUpperCase(), site.locale)}`
                    : undefined,
            }))

        return {
            items,
            collectionId,
            title: page?.layout?.title ?? "Prints",
            description: page?.layout?.description ?? "",
            seo: page ? toPageSeo(page.seo) : toPageSeo(current.seo),
            categories: toCollectionCategories(summaries),
        }
    },
    head: ({ loaderData }) => pageHead(loaderData?.seo),
})

function RouteComponent() {
    const { items, categories, collectionId, title, description } = Route.useLoaderData()
    return <div>
        <CollectionRenderer
            type={"product"}
            pageInfo={{ page: 1, pageSize: items.length, pageCount: 1, total: items.length }}
            collection={items}
            categories={categories}
            currentCollection={collectionId}
            title={title}
            description={description}
        >
        </CollectionRenderer>
    </div>
}
