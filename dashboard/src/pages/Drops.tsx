import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, MapPin, Plus, Trash2 } from "lucide-react";
import { api, type Artwork, type Drop } from "../api";
import { useSite } from "../session";
import { previewUrl, slugify } from "../lib/images";
import { useToast } from "../components/Toast";
import { Alert, Button, Card, ConfirmDialog, Field, PageHeader, Spinner, TextArea, TextInput, errorMessage } from "../components/ui";

function useDropsAndArtworks() {
  const { site } = useSite();
  const drops = useQuery({ queryKey: ["drops", site.id], queryFn: () => api.drops(site.id) });
  const artworks = useQuery({ queryKey: ["artworks", site.id], queryFn: () => api.artworks(site.id) });
  return { drops, artworks };
}

/** Dashboard → Drops: every print drop, newest first. */
export function Drops() {
  const { site } = useSite();
  const { drops, artworks } = useDropsAndArtworks();
  if (drops.isLoading || artworks.isLoading) return <Spinner />;
  if (!drops.data || !artworks.data) return <Alert>{errorMessage(drops.error ?? artworks.error)}</Alert>;
  const bySlug = new Map(artworks.data.artworks.map((a) => [a.slug, a]));
  const siteUrl = site.url?.replace(/\/+$/, "") ?? "";
  return (
    <div>
      <PageHeader
        title="Drops"
        description="A drop is a set of paintings shown together on the website's Drops page, on a map of where each was painted. The newest drop is the one the Drops link opens."
        actions={
          <Link to="/drops/new" className="inline-flex min-h-11 items-center gap-2 rounded-lg bg-stone-900 px-4 text-sm font-medium text-white hover:bg-stone-700">
            <Plus size={18} /> New drop
          </Link>
        }
      />
      {drops.data.drops.length === 0 ? (
        <Alert kind="info">No drops yet. Create one and choose its paintings.</Alert>
      ) : (
        <div className="space-y-2">
          {drops.data.drops.map((d, i) => (
            <Link
              key={d.slug}
              to={`/drops/${d.slug}`}
              className="flex items-center gap-3 rounded-xl border border-stone-200 bg-white p-3 shadow-sm transition hover:border-stone-400"
            >
              <div className="flex -space-x-3">
                {d.artworks.slice(0, 4).map((slug) => {
                  const image = bySlug.get(slug)?.images?.[0];
                  return (
                    <div key={slug} className="size-12 overflow-hidden rounded-lg border-2 border-white bg-stone-100">
                      {image && <img src={previewUrl(image.url, site.url)} alt="" className="h-full w-full object-cover" />}
                    </div>
                  );
                })}
              </div>
              <div className="min-w-0 flex-1">
                <p className="truncate font-medium text-stone-900">{d.title}</p>
                <p className="text-sm text-stone-600">
                  {d.artworks.length} {d.artworks.length === 1 ? "painting" : "paintings"}
                  {siteUrl && ` · ${siteUrl}/drops/${d.slug}`}
                </p>
              </div>
              {i === 0 && <span className="rounded-full bg-green-100 px-2 py-0.5 text-xs font-medium text-green-800">Newest</span>}
            </Link>
          ))}
        </div>
      )}
    </div>
  );
}

export function DropEditor() {
  const { slug } = useParams();
  const { drops, artworks } = useDropsAndArtworks();
  if (drops.isLoading || artworks.isLoading) return <Spinner />;
  if (!drops.data || !artworks.data) return <Alert>{errorMessage(drops.error ?? artworks.error)}</Alert>;
  const drop = slug ? (drops.data.drops.find((d) => d.slug === slug) ?? null) : null;
  if (slug && !drop) {
    return (
      <div className="space-y-4">
        <Alert>That drop doesn't exist (it may have been deleted).</Alert>
        <Link to="/drops" className="text-sm underline">
          Back to drops
        </Link>
      </div>
    );
  }
  return <DropForm key={slug ?? "new"} drop={drop} artworks={artworks.data.artworks} />;
}

function DropForm({ drop, artworks }: { drop: Drop | null; artworks: Artwork[] }) {
  const isNew = drop === null;
  const { site } = useSite();
  const toast = useToast();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [title, setTitle] = useState(drop?.title ?? String(new Date().getFullYear()));
  const [slug, setSlug] = useState(drop?.slug ?? slugify(String(new Date().getFullYear())));
  const [slugTouched, setSlugTouched] = useState(false);
  const [description, setDescription] = useState(drop?.description ?? "");
  const [chosen, setChosen] = useState<string[]>(drop?.artworks ?? []);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);

  const bySlug = new Map(artworks.map((a) => [a.slug, a]));
  const sorted = [...artworks].sort((a, b) => a.title.localeCompare(b.title));
  const unplaced = chosen.filter((s) => !bySlug.get(s)?.location);
  const siteUrl = site.url?.replace(/\/+$/, "") ?? "";

  const toggle = (s: string) => setChosen((c) => (c.includes(s) ? c.filter((x) => x !== s) : [...c, s]));

  const save = async () => {
    setProblem(null);
    if (!title.trim()) return setProblem("Give the drop a title, like 2026.");
    if (isNew && !slug) return setProblem("Choose a web address.");
    setSaving(true);
    try {
      await api.saveDrop(site.id, slug, { title: title.trim(), description, artworks: chosen });
      await queryClient.invalidateQueries({ queryKey: ["drops", site.id] });
      toast.success(isNew ? "Drop created. It's on the website within about a minute." : "Saved.");
      if (isNew) navigate(`/drops/${slug}`, { replace: true });
    } catch (e) {
      setProblem(errorMessage(e));
      toast.error(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  const remove = async () => {
    setDeleting(true);
    try {
      await api.deleteDrop(site.id, slug);
      await queryClient.invalidateQueries({ queryKey: ["drops", site.id] });
      toast.success("Drop deleted.");
      navigate("/drops", { replace: true });
    } catch (e) {
      setConfirmDelete(false);
      toast.error(errorMessage(e));
    } finally {
      setDeleting(false);
    }
  };

  return (
    <div className="pb-4">
      <Link to="/drops" className="mb-3 inline-flex min-h-10 items-center gap-1 text-sm text-stone-600 hover:text-stone-900">
        <ArrowLeft size={16} /> Drops
      </Link>
      <PageHeader
        title={isNew ? "New drop" : title || "Drop"}
        actions={
          !isNew && siteUrl ? (
            <a href={`${siteUrl}/drops/${slug}`} target="_blank" rel="noopener noreferrer" className="text-sm text-stone-600 underline-offset-2 hover:underline">
              View on website
            </a>
          ) : undefined
        }
      />
      <div className="space-y-6">
        <Card title="Drop">
          <Field label="Title" hint="Shown large beside the map, e.g. 2026.">
            {(id) => (
              <TextInput
                id={id}
                maxLength={100}
                value={title}
                onChange={(e) => {
                  setTitle(e.target.value);
                  if (isNew && !slugTouched) setSlug(slugify(e.target.value));
                }}
              />
            )}
          </Field>
          {isNew && (
            <Field label="Web address" hint={`The drop's page will be ${siteUrl}/drops/${slug || "…"}. This can't be changed later.`}>
              {(id) => (
                <TextInput
                  id={id}
                  value={slug}
                  onChange={(e) => {
                    setSlugTouched(true);
                    setSlug(slugify(e.target.value));
                  }}
                />
              )}
            </Field>
          )}
          <Field label="Description (optional)" hint="A line under the title, e.g. “Limited edition plein air prints, December 8th – 31st”.">
            {(id) => <TextArea id={id} rows={2} maxLength={2000} value={description} onChange={(e) => setDescription(e.target.value)} />}
          </Field>
        </Card>

        <Card title="Paintings" description={`${chosen.length} chosen. Each shows on the map at its Location (set on the painting's page).`}>
          {unplaced.length > 0 && (
            <Alert kind="info">
              Not on the map yet (no location): {unplaced.map((s) => bySlug.get(s)?.title ?? s).join(", ")}. Add coordinates on each painting's page.
            </Alert>
          )}
          <ul className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
            {sorted.map((a) => {
              const on = chosen.includes(a.slug);
              const image = a.images?.[0];
              return (
                <li key={a.slug}>
                  <button
                    type="button"
                    aria-pressed={on}
                    onClick={() => toggle(a.slug)}
                    className={`relative block w-full overflow-hidden rounded-lg border-2 text-left transition ${on ? "border-stone-900" : "border-transparent hover:border-stone-300"}`}
                  >
                    <div className="aspect-square bg-stone-100">
                      {image && <img src={previewUrl(image.url, site.url)} alt="" loading="lazy" className="h-full w-full object-cover" />}
                    </div>
                    {on && (
                      <span className="absolute right-1.5 top-1.5 flex size-6 items-center justify-center rounded-full bg-stone-900 text-xs font-semibold text-white">
                        {chosen.indexOf(a.slug) + 1}
                      </span>
                    )}
                    <span className="flex items-center gap-1 px-1 py-1 text-xs text-stone-700">
                      <span className="truncate">{a.title}</span>
                      {a.location && <MapPin size={12} className="shrink-0 text-stone-500" aria-label="Has a location" />}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </Card>

        {problem && <Alert>{problem}</Alert>}
        <div className="flex flex-wrap gap-2">
          <Button busy={saving} onClick={save}>
            {isNew ? "Create drop" : "Save"}
          </Button>
          {!isNew && (
            <Button variant="ghost" className="text-red-700" onClick={() => setConfirmDelete(true)}>
              <Trash2 size={16} /> Delete drop
            </Button>
          )}
        </div>
      </div>
      <ConfirmDialog
        open={confirmDelete}
        title="Delete this drop?"
        body="Its page leaves the website. The paintings and their prints stay as they are."
        confirmLabel="Delete"
        busy={deleting}
        onConfirm={remove}
        onCancel={() => setConfirmDelete(false)}
      />
    </div>
  );
}
