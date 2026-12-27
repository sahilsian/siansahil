import { useState } from "react";
import Breadcrumb from "@/components/breadcrumb";
import Image from "@/components/image";
import { useSite } from "@/contexts/site/siteContext.tsx";
import { startSupplyCheckout } from "@/lib/api/client.ts";
import type { SupplyDoc } from "@/lib/api/types.ts";
import { formatPrice } from "@/lib/store";
import PageLayout from "@/layouts/page";

/** Quick-add buttons beside the quantity. */
const STEPS = [10, 50, 100];

const MONO = "font-mono tabular-nums";
const LABEL = "text-[0.72rem] font-semibold uppercase tracking-[0.14em] text-[var(--color-muted)]";

/**
 * A shop item sold by the unit, laid out like a trade supplier's catalogue page: photo,
 * the price per unit, a specification table, quantity (with +10 / +50 / +100), the running
 * total, and checkout. Pickup only, at the item's address; tax is added at checkout.
 */
const SupplyLayout = ({ supply }: { supply: SupplyDoc }) => {
    const { labels, locale } = useSite();
    const [quantity, setQuantity] = useState(1);
    const [typed, setTyped] = useState("1");
    const [pending, setPending] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const max = Math.max(1, supply.maxQuantity || 1000);
    const unit = supply.unit?.trim() || "unit";
    const money = (cents: number) => formatPrice(cents, supply.currency, locale);
    const image = supply.images[0];

    const set = (n: number) => {
        const next = Math.min(max, Math.max(1, Math.round(n) || 1));
        setQuantity(next);
        setTyped(String(next));
    };
    const checkout = async () => {
        setPending(true);
        setProblem(null);
        try {
            window.location.assign(await startSupplyCheckout(supply.slug, quantity));
        } catch (error) {
            setProblem(error instanceof Error && error.message ? error.message : (labels.checkoutError ?? "Checkout couldn't be opened. Please try again."));
            setPending(false);
        }
    };

    return (
        <PageLayout plain>
            <Breadcrumb items={[{ label: labels.shop ?? "Shop", to: "/shop" }, { label: supply.name }]} />
            <div className={"mt-6 grid gap-10 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.05fr)]"}>
                {/* Photo */}
                <div className={"relative aspect-square overflow-hidden border-2 border-[color:var(--color-text)] bg-[repeating-linear-gradient(45deg,var(--color-surface)_0_12px,var(--color-page)_12px_24px)]"}>
                    {image ? (
                        <Image image={image} className={"h-full w-full"} objectFit={"cover"} objectPosition={"50% 50%"} />
                    ) : (
                        <div className={`flex h-full items-center justify-center ${LABEL}`}>{supply.name}</div>
                    )}
                    <span className={"absolute left-0 top-0 bg-[color:var(--color-text)] px-3 py-1 text-[0.7rem] font-bold uppercase tracking-[0.16em] text-[color:var(--color-page)]"}>
                        {labels.pickupOnly ?? "Pickup only"}
                    </span>
                </div>

                {/* Details and purchase */}
                <div className={"flex flex-col gap-6"}>
                    <div>
                        <p className={LABEL}>{labels.supplyKicker ?? "Supply"}</p>
                        <h1 className={"mt-1 font-display text-[2rem] font-bold leading-tight md:text-[2.6rem]"}>{supply.name}</h1>
                        {supply.description?.trim() && <p className={"mt-3 max-w-[36rem] text-[var(--color-muted)]"}>{supply.description}</p>}
                    </div>

                    <div className={"flex flex-wrap items-baseline gap-x-3 gap-y-1 border-y-2 border-[color:var(--color-text)] py-4"}>
                        <span className={`${MONO} text-[2.4rem] font-bold leading-none`}>{money(supply.priceCents)}</span>
                        <span className={"text-[1.05rem]"}>/ {unit}</span>
                        <span className={`${LABEL} w-full`}>{labels.taxAtCheckout ?? "Tax added at checkout"}</span>
                    </div>

                    {supply.specs.length > 0 && (
                        <table className={"w-full border-collapse text-[0.95rem]"}>
                            <tbody>
                                {supply.specs.map((spec) => (
                                    <tr key={spec.label} className={"border-b border-[var(--color-border)]"}>
                                        <th scope="row" className={`${LABEL} w-2/5 py-2 pr-4 text-left align-top`}>{spec.label}</th>
                                        <td className={`${MONO} py-2`}>{spec.value}</td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    )}

                    {!supply.active ? (
                        <p className={"border-2 border-[color:var(--color-text)] px-4 py-3 font-semibold"}>{labels.notAvailable ?? "Not available right now."}</p>
                    ) : (
                        <div className={"flex flex-col gap-4"}>
                            <div className={"flex flex-wrap items-end gap-3"}>
                                <label className={"flex flex-col gap-1"}>
                                    <span className={LABEL}>{labels.quantity ?? "Quantity"}</span>
                                    <span className={"flex h-12 items-stretch border-2 border-[color:var(--color-text)]"}>
                                        <button type="button" onClick={() => set(quantity - 1)} disabled={quantity <= 1} className={"w-11 text-[1.3rem] font-bold cursor-pointer hover:bg-black/5 disabled:cursor-not-allowed disabled:opacity-30"} aria-label={labels.decreaseQuantity ?? "Decrease quantity"}>−</button>
                                        <input
                                            type="text"
                                            inputMode="numeric"
                                            value={typed}
                                            onChange={(e) => {
                                                const text = e.target.value.replace(/\D/g, "").slice(0, 6);
                                                setTyped(text);
                                                if (text) setQuantity(Math.min(max, Math.max(1, Number(text))));
                                            }}
                                            onBlur={() => set(Number(typed))}
                                            className={`${MONO} w-20 border-x-2 border-[color:var(--color-text)] bg-transparent text-center text-[1.1rem] outline-none`}
                                            aria-label={labels.quantity ?? "Quantity"}
                                        />
                                        <button type="button" onClick={() => set(quantity + 1)} disabled={quantity >= max} className={"w-11 text-[1.3rem] font-bold cursor-pointer hover:bg-black/5 disabled:cursor-not-allowed disabled:opacity-30"} aria-label={labels.increaseQuantity ?? "Increase quantity"}>+</button>
                                    </span>
                                </label>
                                <div className={"flex gap-2"}>
                                    {STEPS.map((step) => (
                                        <button
                                            key={step}
                                            type="button"
                                            onClick={() => set(quantity === 1 ? step : quantity + step)}
                                            disabled={quantity >= max}
                                            className={`${MONO} h-12 border-2 border-[color:var(--color-text)] px-3 font-semibold cursor-pointer hover:bg-[color:var(--color-text)] hover:text-[color:var(--color-page)] disabled:cursor-not-allowed disabled:opacity-30`}
                                        >
                                            +{step}
                                        </button>
                                    ))}
                                </div>
                            </div>

                            <div className={"flex items-baseline justify-between gap-4 bg-[var(--color-surface)] px-4 py-3"}>
                                <span className={`${MONO} text-[0.95rem]`}>
                                    {quantity.toLocaleString()} × {money(supply.priceCents)}
                                </span>
                                <span className={`${MONO} text-[1.4rem] font-bold`}>{money(supply.priceCents * quantity)}</span>
                            </div>

                            <button
                                type="button"
                                onClick={checkout}
                                disabled={pending}
                                className={"h-14 w-full bg-[var(--color-button-bg)] px-6 text-[1.05rem] font-bold uppercase tracking-[0.08em] text-[var(--color-button-text)] cursor-pointer transition-opacity hover:opacity-90 disabled:cursor-wait disabled:opacity-60"}
                            >
                                {labels.checkout ?? "Checkout"}
                            </button>
                            {problem && <p role="alert" className={"text-[0.95rem] text-[var(--color-sold)]"}>{problem}</p>}
                        </div>
                    )}

                    <div className={"flex gap-3 border-2 border-dashed border-[color:var(--color-text)] px-4 py-3"}>
                        <svg viewBox="0 0 24 24" className={"mt-0.5 size-5 shrink-0"} fill="none" stroke="currentColor" strokeWidth="2" aria-hidden>
                            <path d="M12 21s-7-6.2-7-12a7 7 0 0 1 14 0c0 5.8-7 12-7 12z" />
                            <circle cx="12" cy="9" r="2.5" />
                        </svg>
                        <div>
                            <p className={LABEL}>{labels.pickupAt ?? "Pickup only"}</p>
                            <p className={"font-semibold"}>{supply.pickupAddress}</p>
                        </div>
                    </div>
                </div>
            </div>
        </PageLayout>
    );
};

export default SupplyLayout;
