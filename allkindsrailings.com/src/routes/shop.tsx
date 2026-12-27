import { createFileRoute, Link, redirect } from '@tanstack/react-router'
import { getSupplies } from "@/lib/content";
import PageLayout from "@/layouts/page";
import Image from "@/components/image";
import Typography from "@/components/typography";
import { formatPrice } from "@/lib/store";
import { useSite } from "@/contexts/site/siteContext.tsx";

// /shop — the site's shop items. With just one, its page opens straight away.
export const Route = createFileRoute('/shop')({
    component: RouteComponent,
    loader: async ({ context }) => {
        const supplies = await context.queryClient.ensureQueryData({ queryKey: ["supplies"], queryFn: getSupplies })
        if (supplies.length === 1) throw redirect({ to: "/shop/$slug", params: { slug: supplies[0].slug } })
        return { supplies }
    },
})

function RouteComponent() {
    const { supplies } = Route.useLoaderData()
    const { labels, locale } = useSite()
    return (
        <PageLayout title={labels.shop ?? "Shop"} plain>
            {supplies.length === 0 ? (
                <Typography level={"p"} value={labels.notAvailable ?? "Not available right now."} />
            ) : (
                <ul className={"grid gap-6 sm:grid-cols-2 lg:grid-cols-3"}>
                    {supplies.map((s) => (
                        <li key={s.slug}>
                            <Link to={"/shop/$slug"} params={{ slug: s.slug }} className={"group flex flex-col border-2 border-[color:var(--color-text)]"}>
                                <div className={"aspect-square overflow-hidden bg-[var(--color-surface)]"}>
                                    {s.images[0] && <Image image={s.images[0]} className={"h-full w-full transition-opacity group-hover:opacity-90"} objectFit={"cover"} objectPosition={"50% 50%"} />}
                                </div>
                                <div className={"flex items-baseline justify-between gap-3 border-t-2 border-[color:var(--color-text)] px-4 py-3"}>
                                    <span className={"font-semibold"}>{s.name}</span>
                                    <span className={"font-mono tabular-nums"}>{formatPrice(s.priceCents, s.currency, locale)} / {s.unit || "unit"}</span>
                                </div>
                            </Link>
                        </li>
                    ))}
                </ul>
            )}
        </PageLayout>
    )
}
