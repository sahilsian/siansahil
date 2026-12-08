// Release times are typed and shown in Pacific time (Vancouver: PST in winter, PDT in
// summer), whatever time zone the computer editing them is in, and stored in UTC.

const ZONE = "America/Los_Angeles";

/** Minutes Pacific time is behind UTC at the instant `utcMs` (480 in PST, 420 in PDT). */
function offsetMinutes(utcMs: number): number {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: ZONE,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).formatToParts(new Date(utcMs));
  const n = (type: string) => Number(parts.find((p) => p.type === type)?.value);
  const asIfUtc = Date.UTC(n("year"), n("month") - 1, n("day"), n("hour"), n("minute"), n("second"));
  return Math.round((utcMs - asIfUtc) / 60000);
}

/** "2026-12-08T09:00" (a date-time box, Pacific) → "2026-12-08T17:00:00.000Z". Null if empty or invalid. */
export function pacificToUtc(local: string): string | null {
  const m = local.match(/^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/);
  if (!m) return null;
  const wall = Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5]);
  // Two passes settle the offset around daylight-saving changes.
  let utc = wall + offsetMinutes(wall) * 60000;
  utc = wall + offsetMinutes(utc) * 60000;
  return Number.isFinite(utc) ? new Date(utc).toISOString() : null;
}

/** "2026-12-08T17:00:00Z" → "2026-12-08T09:00" for a date-time box (Pacific). */
export function utcToPacificInput(iso: string): string {
  const utc = Date.parse(iso);
  if (!Number.isFinite(utc)) return "";
  return new Date(utc - offsetMinutes(utc) * 60000).toISOString().slice(0, 16);
}

/** "Dec 8, 9:00 AM PST" for display. */
export function formatPacific(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  return new Intl.DateTimeFormat("en-US", {
    timeZone: ZONE,
    month: "short",
    day: "numeric",
    year: d.getFullYear() === new Date().getFullYear() ? undefined : "numeric",
    hour: "numeric",
    minute: "2-digit",
    timeZoneName: "short",
  }).format(d);
}
