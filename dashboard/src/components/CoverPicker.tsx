import { useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ImagePlus, Trash2 } from "lucide-react";
import { api, type Image } from "../api";
import { useSite } from "../session";
import { prepareImage, previewUrl } from "../lib/images";
import { ImageLibraryButton } from "./ImageLibrary";
import { useToast } from "./Toast";
import { Alert, Button, Card, Spinner, errorMessage } from "./ui";

/**
 * The home page's cover: a full-screen picture with a black button in the middle
 * ("Shop my latest print drop", which opens the Prints page). Saved as soon as it's picked.
 */
export function CoverPicker() {
  const { site } = useSite();
  const toast = useToast();
  const queryClient = useQueryClient();
  const queryKey = ["home-cover", site.id];
  const { data, isLoading, error } = useQuery({ queryKey, queryFn: () => api.document(site.id, "page", "home") });
  const [busy, setBusy] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);
  const cover = (data?.data as { cover?: { image: Image; label: string } } | undefined)?.cover;

  const save = async (image: Image | null) => {
    setBusy(true);
    try {
      await api.setHomeCover(site.id, image);
      // The page's text editor below holds the page too: reload both.
      await Promise.all([
        queryClient.invalidateQueries({ queryKey }),
        queryClient.invalidateQueries({ queryKey: ["text-editor", site.id] }),
      ]);
      toast.success(image ? "Cover picture saved. It appears on the website within about a minute." : "Cover picture removed.");
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const upload = async (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    setBusy(true);
    try {
      const { blob, name } = await prepareImage(file);
      const uploaded = await api.uploadImage(site.id, blob, name);
      await save({ ...uploaded, alternativeText: cover?.image.alternativeText });
    } catch (e) {
      toast.error(errorMessage(e));
      setBusy(false);
    } finally {
      if (fileInput.current) fileInput.current.value = "";
    }
  };

  return (
    <Card
      title="Cover picture"
      description="Fills the whole screen at the top of the home page, with a black button in the middle that opens the Prints page. Change the button's words under “Cover picture” below."
    >
      {isLoading ? (
        <Spinner />
      ) : error ? (
        <Alert>{errorMessage(error)}</Alert>
      ) : (
        <>
          {cover ? (
            <div className="relative aspect-video w-full max-w-xl overflow-hidden rounded-lg bg-stone-900">
              <img src={previewUrl(cover.image.url, site.url)} alt={cover.image.alternativeText ?? ""} className="h-full w-full object-cover" />
              <span className="absolute left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 rounded-md bg-black px-4 py-2 text-sm text-white">
                {cover.label}
              </span>
            </div>
          ) : (
            <p className="text-sm text-stone-600">No cover picture: the home page starts with your introduction.</p>
          )}
          <div className="flex flex-wrap gap-3">
            <input ref={fileInput} type="file" accept="image/*" className="hidden" onChange={(e) => upload(e.target.files)} />
            <Button variant="secondary" busy={busy} onClick={() => fileInput.current?.click()}>
              <ImagePlus size={18} /> Upload new
            </Button>
            <ImageLibraryButton
              siteId={site.id}
              siteUrl={site.url}
              current={cover ? [cover.image] : []}
              onPick={(picked) => picked[0] && save({ ...picked[0], alternativeText: picked[0].alternativeText ?? cover?.image.alternativeText })}
            />
            {cover && (
              <Button variant="ghost" disabled={busy} onClick={() => window.confirm("Remove the cover picture from the home page?") && save(null)}>
                <Trash2 size={16} /> Remove
              </Button>
            )}
          </div>
        </>
      )}
    </Card>
  );
}
