import { useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, ArrowRight, ImagePlus, Trash2, X } from "lucide-react";
import { api, type Image } from "../api";
import { useSite } from "../session";
import { prepareImage, previewUrl } from "../lib/images";
import { ImageLibraryButton } from "./ImageLibrary";
import { useToast } from "./Toast";
import { Alert, Button, Card, Spinner, errorMessage } from "./ui";

/**
 * The home page's cover: full-screen pictures that take turns every 3 seconds, with a black
 * button in the middle ("Shop my latest print drop", which opens the Prints page). Every
 * change (add, reorder, remove) is saved straight away.
 */
function move<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

export function CoverPicker() {
  const { site } = useSite();
  const toast = useToast();
  const queryClient = useQueryClient();
  const queryKey = ["home-cover", site.id];
  const { data, isLoading, error } = useQuery({ queryKey, queryFn: () => api.document(site.id, "page", "home") });
  const [busy, setBusy] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);
  const cover = (data?.data as { cover?: { images?: Image[]; image?: Image; label: string } } | undefined)?.cover;
  const images = cover?.images ?? (cover?.image ? [cover.image] : []);

  const save = async (next: Image[], done?: string) => {
    setBusy(true);
    try {
      await api.setHomeCover(site.id, next);
      // The page's text editor below holds the page too: reload both.
      await Promise.all([
        queryClient.invalidateQueries({ queryKey }),
        queryClient.invalidateQueries({ queryKey: ["text-editor", site.id] }),
      ]);
      toast.success(done ?? "Saved. It appears on the website within about a minute.");
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const upload = async (files: FileList | null) => {
    if (!files?.length) return;
    setBusy(true);
    try {
      const added: Image[] = [];
      for (const file of Array.from(files)) {
        const { blob, name } = await prepareImage(file);
        added.push(await api.uploadImage(site.id, blob, name));
      }
      await save([...images, ...added], `Added ${added.length} picture${added.length === 1 ? "" : "s"}.`);
    } catch (e) {
      toast.error(errorMessage(e));
      setBusy(false);
    } finally {
      if (fileInput.current) fileInput.current.value = "";
    }
  };

  return (
    <Card
      title="Cover pictures"
      description="Fill the whole screen just below the introduction on the home page, changing every 3 seconds (visitors can also use the arrows), with a black button in the middle that opens the Prints page. They show in this order. Change the button's words under “Cover picture” below."
    >
      {isLoading ? (
        <Spinner />
      ) : error ? (
        <Alert>{errorMessage(error)}</Alert>
      ) : (
        <>
          {images.length ? (
            <ul className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4">
              {images.map((image, i) => (
                <li key={`${i}-${image.url}`} className="space-y-2">
                  <div className="relative aspect-video overflow-hidden rounded-lg bg-stone-900">
                    <img src={previewUrl(image.url, site.url)} alt={image.alternativeText ?? ""} className="h-full w-full object-cover" />
                    <span className="absolute left-2 top-2 rounded bg-black/70 px-1.5 text-xs text-white">{i + 1}</span>
                  </div>
                  <div className="flex justify-between gap-1">
                    <div className="flex gap-1">
                      <Button
                        variant="ghost"
                        title="Move earlier"
                        aria-label={`Move picture ${i + 1} earlier`}
                        disabled={busy || i === 0}
                        onClick={() => save(move(images, i, i - 1), "Order saved.")}
                      >
                        <ArrowLeft size={16} />
                      </Button>
                      <Button
                        variant="ghost"
                        title="Move later"
                        aria-label={`Move picture ${i + 1} later`}
                        disabled={busy || i === images.length - 1}
                        onClick={() => save(move(images, i, i + 1), "Order saved.")}
                      >
                        <ArrowRight size={16} />
                      </Button>
                    </div>
                    <Button
                      variant="ghost"
                      title="Remove"
                      aria-label={`Remove picture ${i + 1}`}
                      disabled={busy}
                      onClick={() =>
                        save(
                          images.filter((_, n) => n !== i),
                          "Picture removed.",
                        )
                      }
                    >
                      <X size={16} />
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-sm text-stone-600">No cover pictures yet.</p>
          )}
          <div className="flex flex-wrap gap-3">
            <input ref={fileInput} type="file" accept="image/*" multiple className="hidden" onChange={(e) => upload(e.target.files)} />
            <Button variant="secondary" busy={busy} onClick={() => fileInput.current?.click()}>
              <ImagePlus size={18} /> Upload new
            </Button>
            <ImageLibraryButton
              siteId={site.id}
              siteUrl={site.url}
              current={images}
              onPick={(picked) =>
                picked.length && save([...images, ...picked], `Added ${picked.length} picture${picked.length === 1 ? "" : "s"}.`)
              }
            />
            {images.length > 0 && (
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => window.confirm("Remove all the cover pictures from the home page?") && save([], "Cover removed.")}
              >
                <Trash2 size={16} /> Remove all
              </Button>
            )}
          </div>
        </>
      )}
    </Card>
  );
}
