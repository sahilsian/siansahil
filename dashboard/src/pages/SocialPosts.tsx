import { useEffect, useRef, useState } from "react";
import { useQueries, useQuery } from "@tanstack/react-query";
import { Check, Download, ImageOff } from "lucide-react";
import { api, type Artwork } from "../api";
import { useSite } from "../session";
import { previewUrl } from "../lib/images";
import { useToast } from "../components/Toast";
import { Alert, Button, Card, PageHeader, Spinner, errorMessage } from "../components/ui";

/** Instagram portrait post (4:5). */
const POST_W = 1080;
const POST_H = 1350;
const WALL = "#F1EEE8";
const MAX_PAINTINGS = 5;

interface Frame {
  id: string;
  label: string;
  /** Moulding colour; null = unframed (canvas edge with a shadow). */
  color: string | null;
  /** A faint outline for light frames on the light wall. */
  edge?: string;
}

const FRAMES: Frame[] = [
  { id: "black", label: "Black", color: "#1D1B19" },
  { id: "white", label: "White", color: "#FBFAF7", edge: "rgba(0,0,0,0.10)" },
  { id: "oak", label: "Oak", color: "#B88A57" },
  { id: "walnut", label: "Walnut", color: "#5A3B2A" },
  { id: "gold", label: "Gold", color: "#B7954B" },
  { id: "none", label: "No frame", color: null },
];
const frameById = (id: string) => FRAMES.find((f) => f.id === id) ?? FRAMES[0];

interface Pick {
  slug: string;
  frame: string;
}

// ------------------------------------------------------------------ drawing

/**
 * One framed painting whose picture (inside the frame) is `w` × `h` at (`x`, `y`),
 * with a moulding `t` wide around it and a soft shadow on the wall.
 */
function drawFramed(ctx: CanvasRenderingContext2D, photo: ImageBitmap, x: number, y: number, w: number, h: number, t: number, frame: Frame) {
  const border = frame.color ? t : 0;
  const ox = x - border;
  const oy = y - border;
  const ow = w + border * 2;
  const oh = h + border * 2;
  const depth = Math.max(4, Math.min(ow, oh) * 0.02);

  // Shadow on the wall.
  ctx.save();
  ctx.shadowColor = "rgba(40, 30, 20, 0.30)";
  ctx.shadowBlur = depth * 3;
  ctx.shadowOffsetX = depth * 0.4;
  ctx.shadowOffsetY = depth * 1.3;
  ctx.fillStyle = frame.color ?? "#ffffff";
  ctx.fillRect(ox, oy, ow, oh);
  ctx.restore();

  if (frame.color) {
    ctx.fillStyle = frame.color;
    ctx.fillRect(ox, oy, ow, oh);
    // Light from the top left: a lighter top/left edge, a darker bottom/right one.
    const bevel = Math.max(1, t * 0.18);
    ctx.fillStyle = "rgba(255,255,255,0.10)";
    ctx.fillRect(ox, oy, ow, bevel);
    ctx.fillRect(ox, oy, bevel, oh);
    ctx.fillStyle = "rgba(0,0,0,0.14)";
    ctx.fillRect(ox, oy + oh - bevel, ow, bevel);
    ctx.fillRect(ox + ow - bevel, oy, bevel, oh);
    if (frame.edge) {
      ctx.strokeStyle = frame.edge;
      ctx.lineWidth = 1;
      ctx.strokeRect(ox + 0.5, oy + 0.5, ow - 1, oh - 1);
    }
  }

  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(photo, x, y, w, h);

  if (frame.color) {
    // The painting sits slightly inside the frame: a thin inner shadow line.
    const lip = Math.max(1, t * 0.08);
    ctx.fillStyle = "rgba(0,0,0,0.22)";
    ctx.fillRect(x, y, w, lip);
    ctx.fillRect(x, y, lip, h);
  }
}

function clearWall(ctx: CanvasRenderingContext2D) {
  ctx.fillStyle = WALL;
  ctx.fillRect(0, 0, POST_W, POST_H);
  // A gentle light falloff so the wall isn't flat.
  const light = ctx.createRadialGradient(POST_W * 0.45, POST_H * 0.3, 0, POST_W * 0.5, POST_H * 0.5, POST_H * 0.85);
  light.addColorStop(0, "rgba(255,255,255,0.35)");
  light.addColorStop(1, "rgba(0,0,0,0.06)");
  ctx.fillStyle = light;
  ctx.fillRect(0, 0, POST_W, POST_H);
}

/** One painting, centred a little above the middle of the post. */
function drawSingle(ctx: CanvasRenderingContext2D, photo: ImageBitmap, frame: Frame) {
  clearWall(ctx);
  const aspect = photo.width / photo.height;
  const t = frame.color ? 34 : 0;
  const maxW = POST_W * 0.78 - t * 2;
  const maxH = POST_H * 0.7 - t * 2;
  const w = Math.min(maxW, maxH * aspect);
  const h = w / aspect;
  drawFramed(ctx, photo, (POST_W - w) / 2, (POST_H - h) / 2 - POST_H * 0.02, w, h, t, frame);
}

/**
 * Every chosen painting on one wall, in rows (kept in the order chosen). Each row's
 * paintings share a height and fill the width; the split into rows that shows the
 * paintings largest wins.
 */
function drawAll(ctx: CanvasRenderingContext2D, items: { photo: ImageBitmap; frame: Frame }[]) {
  clearWall(ctx);
  if (items.length === 0) return;
  const W = POST_W * 0.86;
  const H = POST_H * 0.8;
  const gap = 44;
  const T = 18;
  const aspects = items.map((i) => i.photo.width / i.photo.height);
  const border = (i: number) => (items[i].frame.color ? T : 0);

  // Every way to cut the list into 1-3 consecutive rows.
  const splits: number[][] = [];
  const n = items.length;
  for (let mask = 0; mask < 1 << (n - 1); mask++) {
    const rows: number[] = [];
    let size = 1;
    for (let i = 0; i < n - 1; i++) {
      if (mask & (1 << i)) {
        rows.push(size);
        size = 1;
      } else size++;
    }
    rows.push(size);
    if (rows.length <= 3) splits.push(rows);
  }

  let best: { heights: number[]; rows: number[][]; area: number } | null = null;
  for (const split of splits) {
    const rows: number[][] = [];
    let start = 0;
    for (const size of split) {
      rows.push(Array.from({ length: size }, (_, k) => start + k));
      start += size;
    }
    // Tallest each row can be while fitting the width.
    let heights = rows.map((row) => {
      const fixed = row.reduce((s, i) => s + border(i) * 2, 0) + gap * (row.length - 1);
      return (W - fixed) / row.reduce((s, i) => s + aspects[i], 0);
    });
    // Then shrink every row alike until the rows fit the height.
    const extra = rows.reduce((s, row) => s + Math.max(...row.map((i) => border(i) * 2)), 0) + gap * (rows.length - 1);
    const total = heights.reduce((s, h) => s + h, 0);
    if (total + extra > H) heights = heights.map((h) => (h * (H - extra)) / total);
    if (heights.some((h) => h <= 0)) continue;
    const area = rows.reduce((s, row, r) => s + row.reduce((a, i) => a + aspects[i] * heights[r] * heights[r], 0), 0);
    if (!best || area > best.area) best = { heights, rows, area };
  }
  if (!best) return;

  const rowOuter = best.rows.map((row, r) => best.heights[r] + Math.max(...row.map((i) => border(i) * 2)));
  const blockH = rowOuter.reduce((s, h) => s + h, 0) + gap * (best.rows.length - 1);
  let y = (POST_H - blockH) / 2 - POST_H * 0.015;
  best.rows.forEach((row, r) => {
    const h = best.heights[r];
    const rowW = row.reduce((s, i) => s + aspects[i] * h + border(i) * 2, 0) + gap * (row.length - 1);
    let x = (POST_W - rowW) / 2;
    for (const i of row) {
      const w = aspects[i] * h;
      const b = border(i);
      // Paintings in a row share a centre line.
      const top = y + (rowOuter[r] - (h + b * 2)) / 2 + b;
      drawFramed(ctx, items[i].photo, x + b, top, w, h, T, items[i].frame);
      x += w + b * 2 + gap;
    }
    y += rowOuter[r] + gap;
  });
}

// ------------------------------------------------------------------ helpers

/** The artwork's main photo, through the server (same origin, so the canvas can be saved). */
async function loadPhoto(siteId: string, slug: string): Promise<ImageBitmap> {
  const response = await fetch(`/api/v1/dashboard/sites/${encodeURIComponent(siteId)}/artworks/${encodeURIComponent(slug)}/photo`, {
    credentials: "same-origin",
  });
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as { message?: string } | null;
    throw new Error(body?.message ?? `The photo couldn't be loaded (error ${response.status}).`);
  }
  const blob = await response.blob();
  // Big scans are scaled down once here; posts never need more than this.
  const probe = await createImageBitmap(blob);
  const longest = Math.max(probe.width, probe.height);
  if (longest <= 2400) return probe;
  const scale = 2400 / longest;
  probe.close();
  return createImageBitmap(blob, {
    resizeWidth: Math.round(probe.width * scale) || undefined,
    resizeHeight: Math.round(probe.height * scale) || undefined,
    resizeQuality: "high",
  });
}

function savePost(canvas: HTMLCanvasElement, filename: string): Promise<void> {
  return new Promise((resolve, reject) => {
    canvas.toBlob(
      (blob) => {
        if (!blob) return reject(new Error("The image couldn't be made."));
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = filename;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
        resolve();
      },
      "image/jpeg",
      0.92,
    );
  });
}

/** A post at full size, shown scaled to its column. */
function PostCanvas({ draw, canvasRef, label }: { draw: ((ctx: CanvasRenderingContext2D) => void) | null; canvasRef: (el: HTMLCanvasElement | null) => void; label: string }) {
  const local = useRef<HTMLCanvasElement | null>(null);
  useEffect(() => {
    const ctx = local.current?.getContext("2d");
    if (ctx && draw) draw(ctx);
  }, [draw]);
  return (
    <canvas
      ref={(el) => {
        local.current = el;
        canvasRef(el);
      }}
      width={POST_W}
      height={POST_H}
      role="img"
      aria-label={label}
      className="h-auto w-full rounded-lg border border-stone-200 bg-stone-100"
    />
  );
}

function FramePicker({ value, onChange, name }: { value: string; onChange: (id: string) => void; name: string }) {
  return (
    <fieldset>
      <legend className="mb-2 text-sm font-medium text-stone-800">Frame</legend>
      <div className="flex flex-wrap gap-2">
        {FRAMES.map((f) => (
          <label
            key={f.id}
            className={`flex min-h-10 cursor-pointer items-center gap-2 rounded-lg border px-3 text-sm ${
              value === f.id ? "border-stone-900 bg-stone-900 text-white" : "border-stone-300 bg-white text-stone-800 hover:bg-stone-50"
            }`}
          >
            <input type="radio" name={name} value={f.id} checked={value === f.id} onChange={() => onChange(f.id)} className="sr-only" />
            <span
              aria-hidden
              className="size-4 rounded-sm border border-black/20"
              style={{ background: f.color ?? "repeating-linear-gradient(45deg,#fff,#fff 3px,#ddd 3px,#ddd 6px)" }}
            />
            {f.label}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

// ------------------------------------------------------------------ page

export function SocialPosts() {
  const { site } = useSite();
  const toast = useToast();
  const artworks = useQuery({ queryKey: ["artworks", site.id], queryFn: () => api.artworks(site.id) });
  const [picks, setPicks] = useState<Pick[]>([]);
  const [saving, setSaving] = useState(false);
  const canvases = useRef(new Map<string, HTMLCanvasElement>());

  const photos = useQueries({
    queries: picks.map((p) => ({
      queryKey: ["social-photo", site.id, p.slug],
      queryFn: () => loadPhoto(site.id, p.slug),
      staleTime: Infinity,
      retry: false,
    })),
  });

  if (artworks.isLoading) return <Spinner />;
  if (!artworks.data) return <Alert>{errorMessage(artworks.error)}</Alert>;
  const all = artworks.data.artworks.filter((a) => a.images?.length > 0);
  const bySlug = new Map(all.map((a) => [a.slug, a]));

  const toggle = (slug: string) =>
    setPicks((current) =>
      current.some((p) => p.slug === slug)
        ? current.filter((p) => p.slug !== slug)
        : current.length >= MAX_PAINTINGS
          ? current
          : [...current, { slug, frame: "black" }],
    );
  const setFrame = (slug: string, frame: string) => setPicks((current) => current.map((p) => (p.slug === slug ? { ...p, frame } : p)));

  const ready = picks.map((p, i) => ({ pick: p, photo: photos[i]?.data }));
  const allLoaded = picks.length > 0 && ready.every((r) => r.photo);
  const drawCombined = allLoaded
    ? (ctx: CanvasRenderingContext2D) => drawAll(ctx, ready.map((r) => ({ photo: r.photo!, frame: frameById(r.pick.frame) })))
    : null;

  const fileFor = (p: Pick) => `${p.slug}-${frameById(p.frame).id}-frame.jpg`;
  const download = async (key: string, filename: string) => {
    const canvas = canvases.current.get(key);
    if (!canvas) return;
    try {
      await savePost(canvas, filename);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };
  const downloadEverything = async () => {
    setSaving(true);
    try {
      for (const p of picks) {
        await download(p.slug, fileFor(p));
        // Browsers can drop downloads started all at once.
        await new Promise((r) => setTimeout(r, 400));
      }
      if (picks.length > 1) await download("all", "all-paintings.jpg");
      toast.success("Downloaded. Check your Downloads folder.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div>
      <PageHeader
        title="Social posts"
        description={`Choose up to ${MAX_PAINTINGS} paintings. Each gets its own framed post, plus one post with all of them. Posts are 1080 × 1350 JPGs, Instagram's portrait size.`}
        actions={
          picks.length > 0 && (
            <Button busy={saving} disabled={!allLoaded} onClick={downloadEverything}>
              <Download size={16} /> Download all ({picks.length + (picks.length > 1 ? 1 : 0)})
            </Button>
          )
        }
      />

      <div className="space-y-6">
        <Card
          title="Paintings"
          description={`${picks.length} of ${MAX_PAINTINGS} chosen. They appear in the order you pick them.`}
        >
          {all.length === 0 ? (
            <p className="text-sm text-stone-500">No artworks with photos yet.</p>
          ) : (
            <ul className="grid grid-cols-3 gap-3 sm:grid-cols-4 lg:grid-cols-6">
              {all.map((a: Artwork) => {
                const order = picks.findIndex((p) => p.slug === a.slug);
                const chosen = order >= 0;
                const full = !chosen && picks.length >= MAX_PAINTINGS;
                return (
                  <li key={a.slug}>
                    <button
                      type="button"
                      onClick={() => toggle(a.slug)}
                      disabled={full}
                      aria-pressed={chosen}
                      className={`group relative block w-full overflow-hidden rounded-lg border-2 text-left transition ${
                        chosen ? "border-stone-900" : "border-transparent hover:border-stone-300"
                      } disabled:cursor-not-allowed disabled:opacity-40`}
                    >
                      <div className="aspect-square bg-stone-100">
                        <img src={previewUrl(a.images[0].url, site.url)} alt="" loading="lazy" className="h-full w-full object-cover" />
                      </div>
                      {chosen && (
                        <span className="absolute right-1.5 top-1.5 flex size-6 items-center justify-center rounded-full bg-stone-900 text-xs font-semibold text-white">
                          {order + 1}
                        </span>
                      )}
                      <span className="block truncate px-1 py-1 text-xs text-stone-700">{a.title}</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </Card>

        {picks.length > 0 && (
          <>
            <section aria-labelledby="single-posts" className="space-y-3">
              <h2 id="single-posts" className="text-base font-semibold text-stone-900">
                One post per painting
              </h2>
              <div className="grid gap-5 md:grid-cols-2 xl:grid-cols-3">
                {ready.map(({ pick, photo }, i) => {
                  const artwork = bySlug.get(pick.slug);
                  const query = photos[i];
                  const frame = frameById(pick.frame);
                  return (
                    <Card key={pick.slug} title={`${i + 1}. ${artwork?.title ?? pick.slug}`}>
                      {query?.error ? (
                        <div className="flex aspect-[4/5] flex-col items-center justify-center gap-2 rounded-lg bg-stone-100 p-4 text-center text-sm text-stone-600">
                          <ImageOff size={22} /> {errorMessage(query.error)}
                        </div>
                      ) : !photo ? (
                        <div className="flex aspect-[4/5] items-center justify-center rounded-lg bg-stone-100">
                          <Spinner label="Loading photo…" />
                        </div>
                      ) : (
                        <PostCanvas
                          label={`${artwork?.title ?? pick.slug} in a ${frame.label.toLowerCase()} frame`}
                          draw={(ctx) => drawSingle(ctx, photo, frame)}
                          canvasRef={(el) => (el ? canvases.current.set(pick.slug, el) : canvases.current.delete(pick.slug))}
                        />
                      )}
                      <FramePicker name={`frame-${pick.slug}`} value={pick.frame} onChange={(f) => setFrame(pick.slug, f)} />
                      <div className="flex flex-wrap gap-2">
                        <Button variant="secondary" disabled={!photo} onClick={() => download(pick.slug, fileFor(pick))}>
                          <Download size={16} /> Download JPG
                        </Button>
                        <Button variant="ghost" onClick={() => toggle(pick.slug)}>
                          Remove
                        </Button>
                      </div>
                    </Card>
                  );
                })}
              </div>
            </section>

            {picks.length > 1 && (
              <section aria-labelledby="all-post" className="space-y-3">
                <h2 id="all-post" className="text-base font-semibold text-stone-900">
                  All paintings
                </h2>
                <div className="grid gap-5 md:grid-cols-2 xl:grid-cols-3">
                  <Card description="Each painting keeps the frame chosen above.">
                    {drawCombined ? (
                      <PostCanvas
                        label="All chosen paintings framed together"
                        draw={drawCombined}
                        canvasRef={(el) => (el ? canvases.current.set("all", el) : canvases.current.delete("all"))}
                      />
                    ) : (
                      <div className="flex aspect-[4/5] items-center justify-center rounded-lg bg-stone-100">
                        <Spinner label="Loading photos…" />
                      </div>
                    )}
                    <div>
                      <Button variant="secondary" disabled={!drawCombined} onClick={() => download("all", "all-paintings.jpg")}>
                        <Download size={16} /> Download JPG
                      </Button>
                    </div>
                  </Card>
                </div>
              </section>
            )}
          </>
        )}
        {picks.length === 0 && all.length > 0 && (
          <p className="flex items-center gap-2 text-sm text-stone-500">
            <Check size={16} /> Pick a painting above to start.
          </p>
        )}
      </div>
    </div>
  );
}
