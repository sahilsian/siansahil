import { createFileRoute } from '@tanstack/react-router'
import { getSupply } from "@/lib/content";
import SupplyLayout from "@/layouts/shop/supply.tsx";
import { formatPrice } from "@/lib/store";

// /shop/<slug> — one shop item (e.g. spindles): price per unit, quantity, checkout; pickup only.
export const Route = createFileRoute('/shop_/$slug')({
    component: RouteComponent,
    loader: async ({ context, params }) => ({
        supply: await context.queryClient.ensureQueryData({ queryKey: ["supply", params.slug], queryFn: () => getSupply(params.slug) }),
    }),
    head: ({ loaderData }) => {
        if (!loaderData) return {}
        const { supply } = loaderData
        const description = `${supply.name}: ${formatPrice(supply.priceCents, supply.currency)} per ${supply.unit || "unit"}. Pickup at ${supply.pickupAddress}.`
        return {
            meta: [
                { title: supply.name },
                { name: "description", content: description },
                { property: "og:title", content: supply.name },
                { property: "og:description", content: description },
            ],
        }
    },
})

function RouteComponent() {
    const { supply } = Route.useLoaderData()
    return <SupplyLayout key={supply.slug} supply={supply} />
}
