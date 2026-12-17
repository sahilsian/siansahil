import { useQuery } from "@tanstack/react-query";
import { Eye } from "lucide-react";
import { api, type ViewCounts } from "../api";
import { useSite } from "../session";

/** Page views for every painting and print on the site (loaded once, shared by every row). */
export function useViews() {
  const { site } = useSite();
  return useQuery({ queryKey: ["views", site.id], queryFn: () => api.views(site.id), staleTime: 60_000 });
}

/** "👁 312 views · 30 days", with the last 7 days and all time on hover. */
export function ViewCount({ kind, slug }: { kind: "artworks" | "prints"; slug: string }) {
  const { data } = useViews();
  if (!data) return null;
  const counts: ViewCounts = data[kind][slug] ?? { last7: 0, last30: 0, total: 0 };
  const plural = (n: number) => `${n.toLocaleString()} view${n === 1 ? "" : "s"}`;
  return (
    <span
      className="inline-flex items-center gap-1 text-xs text-stone-500"
      title={`Last 7 days: ${plural(counts.last7)} · Last 30 days: ${plural(counts.last30)} · All time: ${plural(counts.total)}`}
    >
      <Eye size={13} aria-hidden /> {plural(counts.last30)} <span className="text-stone-400">· 30 days</span>
    </span>
  );
}
