import { useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ImagePlus, Plus, Trash2, X } from "lucide-react";
import { api, type Image, type Supply } from "../api";
import { useSite } from "../session";
import { centsToInput, formatMoney, parseDollars } from "../lib/money";
import { prepareImage, previewUrl } from "../lib/images";
import { ImageLibraryButton } from "../components/ImageLibrary";
import { useToast } from "../components/Toast";
import { Alert, Button, Card, Field, PageHeader, Spinner, TextArea, TextInput, errorMessage } from "../components/ui";

interface Draft {
  name: string;
  description: string;
  unit: string;
  price: string;
  maxQuantity: string;
  pickupAddress: string;
  active: boolean;
  images: Image[];
  specs: { label: string; value: string }[];
}

const toDraft = (s: Supply): Draft => ({
  name: s.name,
  description: s.description ?? "",
  unit: s.unit ?? "",
  price: centsToInput(s.priceCents),
  maxQuantity: String(s.maxQuantity ?? 1000),
  pickupAddress: s.pickupAddress ?? "",
  active: s.active !== false,
  images: s.images ?? [],
  specs: s.specs ?? [],
});

/** One shop item: its name, price, photos, specifications and where it's picked up. */
function SupplyEditor({ supply, currency }: { supply: Supply; currency: string }) {
  const { site } = useSite();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [draft, setDraft] = useState<Draft>(() => toDraft(supply));
  const [saving, setSaving] = useState(false);
  const [uploading, setUploading] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  useEffect(() => setDraft(toDraft(supply)), [supply]);
  const update = (patch: Partial<Draft>) => setDraft((d) => ({ ...d, ...patch }));
  const dirty = JSON.stringify(draft) !== JSON.stringify(toDraft(supply));

  const addFiles = async (files: FileList | null) => {
    if (!files?.length) return;
    for (const file of Array.from(files)) {
      setUploading((n) => n + 1);
      try {
        const { blob, name } = await prepareImage(file);
        const uploaded = await api.uploadImage(site.id, blob, name);
        setDraft((d) => ({ ...d, images: [...d.images, { ...uploaded, alternativeText: d.name || undefined }] }));
      } catch (e) {
        setError(errorMessage(e));
      } finally {
        setUploading((n) => n - 1);
      }
    }
    if (fileInput.current) fileInput.current.value = "";
  };

  const save = async () => {
    setError(null);
    const priceCents = parseDollars(draft.price);
    if (priceCents === null) return setError("Enter the price, e.g. 11.99.");
    const maxQuantity = Number(draft.maxQuantity);
    if (!Number.isInteger(maxQuantity) || maxQuantity < 1) return setError("Enter the most someone can buy in one order, e.g. 1000.");
    setSaving(true);
    try {
      await api.saveSupply(site.id, supply.slug, {
        name: draft.name,
        description: draft.description,
        unit: draft.unit,
        priceCents,
        maxQuantity,
        pickupAddress: draft.pickupAddress,
        active: draft.active,
        images: draft.images.map(({ url, width, height, alternativeText, name }) => ({ url, width, height, alternativeText, name })),
        specs: draft.specs,
      });
      await queryClient.invalidateQueries({ queryKey: ["supplies", site.id] });
      toast.success("Saved. Changes appear on the website within about a minute.");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  const unit = draft.unit.trim() || "unit";
  const price = parseDollars(draft.price);

  return (
    <div className="space-y-5">
      <Card title="Item">
        <label className="flex min-h-11 cursor-pointer items-center gap-3">
          <input
            type="checkbox"
            className="size-5 accent-stone-900"
            checked={draft.active}
            onChange={(e) => update({ active: e.target.checked })}
          />
          <span className="text-sm text-stone-800">On sale on the website</span>
        </label>
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label="Name">{(id) => <TextInput id={id} value={draft.name} onChange={(e) => update({ name: e.target.value })} />}</Field>
          <Field label="Sold per" hint='What one is called, e.g. "spindle"'>
            {(id) => <TextInput id={id} value={draft.unit} placeholder="spindle" onChange={(e) => update({ unit: e.target.value })} />}
          </Field>
          <Field
            label={`Price per ${unit}`}
            hint={`Tax (GST + PST) is added at checkout.${price !== null ? ` Shown as ${formatMoney(price, currency)} ${currency}.` : ""}`}
          >
            {(id) => <TextInput id={id} inputMode="decimal" value={draft.price} onChange={(e) => update({ price: e.target.value })} />}
          </Field>
          <Field label="Most per order">
            {(id) => (
              <TextInput id={id} inputMode="numeric" value={draft.maxQuantity} onChange={(e) => update({ maxQuantity: e.target.value })} />
            )}
          </Field>
        </div>
        <Field label="Pickup address" hint="Pickup only: buyers collect their order here.">
          {(id) => <TextInput id={id} value={draft.pickupAddress} onChange={(e) => update({ pickupAddress: e.target.value })} />}
        </Field>
        <Field label="Description" hint="Optional. Keep it short.">
          {(id) => <TextArea id={id} value={draft.description} onChange={(e) => update({ description: e.target.value })} />}
        </Field>
      </Card>

      <Card title="Specifications" description="Shown as a table, e.g. Height · 36 in, Material · Primed pine.">
        {draft.specs.map((spec, i) => (
          <div key={i} className="flex items-end gap-2">
            <div className="flex-1">
              <Field label={i === 0 ? "Name" : ""}>
                {(id) => (
                  <TextInput
                    id={id}
                    value={spec.label}
                    placeholder="Height"
                    onChange={(e) => update({ specs: draft.specs.map((s, n) => (n === i ? { ...s, label: e.target.value } : s)) })}
                  />
                )}
              </Field>
            </div>
            <div className="flex-1">
              <Field label={i === 0 ? "Value" : ""}>
                {(id) => (
                  <TextInput
                    id={id}
                    value={spec.value}
                    placeholder="36 in"
                    onChange={(e) => update({ specs: draft.specs.map((s, n) => (n === i ? { ...s, value: e.target.value } : s)) })}
                  />
                )}
              </Field>
            </div>
            <Button
              variant="ghost"
              aria-label="Remove specification"
              onClick={() => update({ specs: draft.specs.filter((_, n) => n !== i) })}
            >
              <Trash2 size={16} />
            </Button>
          </div>
        ))}
        <div>
          <Button variant="secondary" onClick={() => update({ specs: [...draft.specs, { label: "", value: "" }] })}>
            <Plus size={16} /> Add specification
          </Button>
        </div>
      </Card>

      <Card title="Photos">
        {draft.images.length > 0 && (
          <ul className="grid grid-cols-3 gap-3 sm:grid-cols-5">
            {draft.images.map((image, i) => (
              <li key={`${i}-${image.url}`} className="relative aspect-square overflow-hidden rounded-lg bg-stone-100">
                <img src={previewUrl(image.url, site.url)} alt="" className="h-full w-full object-cover" />
                <button
                  type="button"
                  aria-label="Remove photo"
                  onClick={() => update({ images: draft.images.filter((_, n) => n !== i) })}
                  className="absolute right-1 top-1 rounded-full bg-white/90 p-1 text-stone-800 shadow"
                >
                  <X size={14} />
                </button>
              </li>
            ))}
          </ul>
        )}
        <div className="flex flex-wrap gap-3">
          <input ref={fileInput} type="file" accept="image/*" multiple className="hidden" onChange={(e) => addFiles(e.target.files)} />
          <Button variant="secondary" busy={uploading > 0} onClick={() => fileInput.current?.click()}>
            <ImagePlus size={18} /> {uploading > 0 ? "Uploading…" : "Upload new"}
          </Button>
          <ImageLibraryButton
            siteId={site.id}
            siteUrl={site.url}
            current={draft.images}
            onPick={(picked) => update({ images: [...draft.images, ...picked] })}
          />
        </div>
      </Card>

      {error && <Alert>{error}</Alert>}
      <div className="flex gap-3">
        <Button onClick={save} busy={saving} disabled={!dirty && supply.stripe?.priceId != null}>
          Save
        </Button>
        {dirty && (
          <Button variant="ghost" onClick={() => setDraft(toDraft(supply))} disabled={saving}>
            Discard changes
          </Button>
        )}
      </div>
    </div>
  );
}

/** The site's shop: items sold by the unit (e.g. spindles), paid online, picked up at the yard. */
export function Shop() {
  const { site } = useSite();
  const { data, isLoading, error } = useQuery({ queryKey: ["supplies", site.id], queryFn: () => api.supplies(site.id) });
  const currency = "CAD";
  if (isLoading) return <Spinner />;
  if (error || !data) return <Alert>{errorMessage(error)}</Alert>;
  return (
    <div>
      <PageHeader
        title="Shop"
        description="Sold on the website at one price each, tax added at checkout, pickup only. Orders appear in Orders."
      />
      {!data.stripeConfigured && (
        <div className="mb-5">
          <Alert kind="info">
            Stripe isn't connected for this site yet, so nothing can be sold online. Ask your website administrator to connect it.
          </Alert>
        </div>
      )}
      {data.supplies.length === 0 ? (
        <Alert kind="info">No shop items yet.</Alert>
      ) : (
        <div className="space-y-10">
          {data.supplies.map((s) => (
            <section key={s.slug} className="space-y-3">
              {data.supplies.length > 1 && <h2 className="text-lg font-semibold text-stone-900">{s.name}</h2>}
              {!s.stripe?.priceId && data.stripeConfigured && (
                <Alert kind="info">Press Save once to put this on sale through Stripe.</Alert>
              )}
              <SupplyEditor supply={s} currency={currency} />
            </section>
          ))}
        </div>
      )}
    </div>
  );
}
