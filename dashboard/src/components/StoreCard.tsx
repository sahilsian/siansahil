import { useEffect, useState, type MutableRefObject } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api, type Artwork } from "../api";
import { Alert, Card, Field, TextInput, errorMessage } from "./ui";

/** On/off switch for the original painting. */
function OriginalSwitch({ on, onChange }: { on: boolean; onChange: (on: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      onClick={() => onChange(!on)}
      className="flex min-h-12 w-full items-center gap-3 rounded-lg border border-stone-200 px-3 text-left hover:bg-stone-50"
    >
      <span className={`relative inline-flex h-6 w-11 shrink-0 rounded-full transition-colors ${on ? "bg-green-600" : "bg-stone-300"}`}>
        <span className={`absolute top-0.5 size-5 rounded-full bg-white shadow transition-transform ${on ? "translate-x-5.5" : "translate-x-0.5"}`} />
      </span>
      <span className="flex-1">
        <span className="block text-sm font-medium text-stone-900">Original available</span>
        <span className={`block text-xs ${on ? "text-green-800" : "text-stone-500"}`}>
          {on ? "Offered to visitors: choose how below" : "Not offered (sold, or not for sale)"}
        </span>
      </span>
    </button>
  );
}

type Mode = "inquiry" | "online";

/** "2500" / "2,500.50" → cents; null if it isn't a price. */
function toCents(text: string): number | null {
  const n = Number(text.replace(/[$,\s]/g, ""));
  return Number.isFinite(n) && n > 0 ? Math.round(n * 100) : null;
}

/**
 * Whether the original painting is offered, and how: by inquiry (visitors ask), or bought
 * online at a set price (a Stripe checkout; once paid it's marked Sold automatically).
 * Prints are separate listings on the Prints page. The page's Save button applies this.
 */
export function StoreCard({
  siteId,
  artwork,
  submitRef,
  onPendingChange,
}: {
  siteId: string;
  artwork: Artwork;
  /** The page's Save button calls this to apply the change too. Resolves false if it failed. */
  submitRef?: MutableRefObject<(() => Promise<boolean>) | null>;
  /** True while the switch differs from what's live. */
  onPendingChange?: (pending: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const liveState = (store: Artwork["store"]) => ({
    on: Boolean(store?.originalAvailable),
    mode: (store?.original?.active ? "online" : "inquiry") as Mode,
    price: store?.original?.active ? String(store.original.priceCents / 100) : "",
  });
  const [live, setLive] = useState(() => liveState(artwork.store));
  const [on, setOn] = useState(live.on);
  const [mode, setMode] = useState<Mode>(live.mode);
  const [price, setPrice] = useState(live.price);
  const [error, setError] = useState<string | null>(null);
  const pending =
    on !== live.on || (on && (mode !== live.mode || (mode === "online" && toCents(price) !== toCents(live.price))));
  const sold = artwork.availability?.status === "sold";

  useEffect(() => {
    onPendingChange?.(pending);
  }, [pending, onPendingChange]);
  useEffect(() => () => onPendingChange?.(false), [onPendingChange]);

  const apply = async (): Promise<boolean> => {
    setError(null);
    const cents = on && mode === "online" ? toCents(price) : undefined;
    if (cents === null) {
      setError("Enter the original's price, e.g. 2500.");
      return false;
    }
    try {
      const { store } = on ? await api.setOriginalAvailable(siteId, artwork.slug, true, cents) : await api.removeFromStore(siteId, artwork.slug);
      setLive(liveState(store));
      await queryClient.invalidateQueries({ queryKey: ["artworks", siteId] });
      return true;
    } catch (e) {
      setError(errorMessage(e));
      return false;
    }
  };
  if (submitRef) submitRef.current = apply;

  return (
    <Card title="Original" description="Prints are separate listings: create them on the Prints page and choose this painting.">
      {error && <Alert>{error}</Alert>}
      {sold && !on && <Alert kind="info">Sold. Turn this on again to offer it (for example, after a returned sale).</Alert>}
      <OriginalSwitch on={on} onChange={setOn} />
      {on && (
        <div className="space-y-3">
          <div className="grid gap-2 sm:grid-cols-2" role="radiogroup" aria-label="How the original is sold">
            {(
              [
                ["inquiry", "By inquiry", "Visitors send you a message about it"],
                ["online", "Buy online", "Visitors pay through Stripe; it's marked Sold once paid"],
              ] as const
            ).map(([value, label, hint]) => (
              <label
                key={value}
                className={`flex min-h-12 cursor-pointer items-start gap-3 rounded-lg border px-3 py-2 ${mode === value ? "border-stone-900 bg-stone-50" : "border-stone-200"}`}
              >
                <input type="radio" name="original-mode" className="mt-1 accent-stone-900" checked={mode === value} onChange={() => setMode(value)} />
                <span>
                  <span className="block text-sm font-medium text-stone-900">{label}</span>
                  <span className="block text-xs text-stone-500">{hint}</span>
                </span>
              </label>
            ))}
          </div>
          {mode === "online" && (
            <Field label="Price" hint="Shipping is added at checkout from your shipping options.">
              {(id) => (
                <TextInput id={id} inputMode="decimal" placeholder="e.g. 2500" value={price} onChange={(e) => setPrice(e.target.value)} />
              )}
            </Field>
          )}
        </div>
      )}
      {pending && <p className="text-xs text-stone-500">Press Save changes to apply this.</p>}
    </Card>
  );
}
