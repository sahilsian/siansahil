import { createFileRoute } from '@tanstack/react-router'
import PageLayout from "@/layouts/page";
import Completion from "@/components/completion";

// /order-complete?session_id=cs_…: where Stripe sends buyers after they pay for a print.
// Stripe emails the receipt; the artist is notified separately (server webhook).
export const Route = createFileRoute('/order-complete')({
    validateSearch: (search: Record<string, unknown>): { session_id?: string } => ({
        session_id: typeof search.session_id === "string" && search.session_id.startsWith("cs_") ? search.session_id : undefined,
    }),
    head: () => ({ meta: [{ title: "Thank you for your order" }, { name: "robots", content: "noindex" }] }),
    component: RouteComponent,
})

function RouteComponent() {
    const { session_id } = Route.useSearch()
    // No page heading or margin lines: the completion box carries its own "Thank you".
    return (
        <PageLayout plain>
            <Completion sessionId={session_id} />
        </PageLayout>
    )
}
