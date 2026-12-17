import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronDown, Mail, RotateCcw, Send } from "lucide-react";
import { api, type Order } from "../api";
import { useSite } from "../session";
import { formatMoney } from "../lib/money";
import { orderNumber } from "../lib/chitchats";
import { RichTextEditor } from "./RichTextEditor";
import { useToast } from "./Toast";
import { Alert, Button, ConfirmDialog, Field, Spinner, TextInput, errorMessage } from "./ui";

const when = (iso: string) => new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

/** Markdown-ish message → a short plain preview for the history list. */
const preview = (body: string) =>
  body
    .replace(/!\[[^\]]*\]\([^)]*\)/g, "[image]")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*#_>`-]/g, "")
    .replace(/\s+/g, " ")
    .trim();

/** Text that can't turn into bold, a link or a heading by accident (those few symbols dropped). */
const plain = (text: string) => text.replace(/[*_[\]#]/g, "");

/** "Your order #3F9A21C7" */
const defaultSubject = (order: Order) => `Your order #${orderNumber(order)}`;

/**
 * The message every email starts from: the order's details, then a greeting to write under.
 *
 *   **Order #3F9A21C7**
 *   - Mount Pleasant | Archival 24 x 36 × 2
 *   - Total paid: $195 CAD (includes $15 CAD shipping)
 *   - Delivery: Canadian shipping
 *   - Ship to: Ana Buyer, 1 Main St, Vancouver BC V5V 1A1, CA
 *
 *   Hi Ana,
 */
function orderTemplate(order: Order): string {
  // "$195 CAD"
  const code = order.currency.toUpperCase();
  const money = (cents: number) => {
    try {
      const amount = new Intl.NumberFormat("en-CA", {
        style: "currency",
        currency: code,
        currencyDisplay: "narrowSymbol",
        minimumFractionDigits: cents % 100 === 0 ? 0 : 2,
      }).format(cents / 100);
      return `${amount} ${code}`;
    } catch {
      return `${formatMoney(cents, code)} ${code}`;
    }
  };
  const a = order.shippingAddress;
  const address = a
    ? [a.name, a.line1, a.line2, [a.city, a.state, a.postal_code].filter(Boolean).join(" "), a.country].filter(Boolean).join(", ")
    : "";
  const lines = [
    `**Order #${orderNumber(order)}**`,
    "",
    `- ${plain(order.printName)}${order.quantity > 1 ? ` × ${order.quantity}` : ""}`,
    `- Total paid: ${money(order.amountTotalCents)}${order.shippingCents > 0 ? ` (includes ${money(order.shippingCents)} shipping)` : ""}`,
  ];
  if (order.shippingMethod) lines.push(`- Delivery: ${plain(order.shippingMethod)}`);
  if (address) lines.push(`- Ship to: ${plain(address)}`);
  const first = (order.customerName ?? a?.name ?? "").trim().split(/\s+/)[0];
  lines.push("", first ? `Hi ${plain(first)},` : "Hi,", "");
  return lines.join("\n");
}

/**
 * Client communication: email the buyer about this order (shipped, a delay, a question),
 * written with the rich text editor and sent in the site's email design. Replies go to the
 * site's own address. Everything sent is listed here.
 */
export function ClientCommunication({ order }: { order: Order }) {
  const { site } = useSite();
  const toast = useToast();
  const queryClient = useQueryClient();
  const [open, setOpen] = useState(false);
  const queryKey = ["order-messages", site.id, order.id];
  const history = useQuery({ queryKey, queryFn: () => api.orderMessages(site.id, order.id), enabled: open });
  // Each new email starts from the order's details (see orderTemplate).
  const [subject, setSubject] = useState(() => defaultSubject(order));
  const [body, setBody] = useState(() => orderTemplate(order));
  // Bumped after sending (or resetting), so the editor starts again from the template.
  const [editorKey, setEditorKey] = useState(0);
  const [confirming, setConfirming] = useState(false);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const count = history.data?.messages.length;

  const send = async () => {
    setConfirming(false);
    setSending(true);
    setError(null);
    try {
      await api.sendOrderMessage(site.id, order.id, subject.trim(), body);
      await queryClient.invalidateQueries({ queryKey });
      reset();
      toast.success(`Sent to ${order.customerEmail}.`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setSending(false);
    }
  };

  function reset() {
    setSubject(defaultSubject(order));
    setBody(orderTemplate(order));
    setEditorKey((k) => k + 1);
  }

  // Something written beyond the template.
  const ready = subject.trim() !== "" && body.trim() !== "" && body.trim() !== orderTemplate(order).trim();

  return (
    <div className="rounded-lg border border-stone-200">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="flex min-h-11 w-full items-center justify-between gap-3 px-3 text-left text-sm font-medium text-stone-800 hover:bg-stone-50"
      >
        <span className="inline-flex items-center gap-2">
          <Mail size={16} /> Client communication
          {count ? <span className="rounded-full bg-stone-100 px-2 py-0.5 text-xs text-stone-600">{count} sent</span> : null}
        </span>
        <ChevronDown size={16} className={`transition-transform ${open ? "rotate-180" : ""}`} />
      </button>

      {open && (
        <div className="space-y-4 border-t border-stone-200 p-3">
          {!order.customerEmail ? (
            <Alert kind="info">This order has no email address. Add one with Edit to write to the buyer.</Alert>
          ) : (
            <>
              {history.isLoading ? (
                <Spinner />
              ) : history.error ? (
                <Alert>{errorMessage(history.error)}</Alert>
              ) : history.data && history.data.messages.length > 0 ? (
                <ol className="space-y-2">
                  {history.data.messages.map((m) => (
                    <li key={m.id} className="rounded-lg bg-stone-50 px-3 py-2 text-sm">
                      <details>
                        <summary className="cursor-pointer list-none">
                          <span className="font-medium text-stone-900">{m.subject}</span>
                          <span className="block text-xs text-stone-500">
                            {when(m.sentAt)} · to {m.sentTo} · by {m.sentBy}
                          </span>
                        </summary>
                        <p className="mt-2 whitespace-pre-line text-stone-700">{preview(m.body)}</p>
                      </details>
                    </li>
                  ))}
                </ol>
              ) : (
                <p className="text-sm text-stone-600">Nothing sent about this order yet.</p>
              )}

              <div className="space-y-3">
                <p className="text-sm text-stone-700">
                  To <span className="font-medium">{order.customerName ?? "the buyer"}</span> &lt;{order.customerEmail}&gt;. Replies come to your
                  site's email.
                </p>
                <Field label="Subject">
                  {(id) => (
                    <TextInput id={id} value={subject} placeholder="e.g. Your print has shipped" onChange={(e) => setSubject(e.target.value)} />
                  )}
                </Field>
                <Field label="Message">
                  {(id) => (
                    <RichTextEditor key={editorKey} id={id} value={body} onChange={setBody} images={{ siteId: site.id, siteUrl: site.url }} />
                  )}
                </Field>
                {error && <Alert>{error}</Alert>}
                <div className="flex flex-wrap gap-3">
                  <Button onClick={() => setConfirming(true)} disabled={!ready} busy={sending}>
                    <Send size={16} /> Send email
                  </Button>
                  <Button variant="ghost" onClick={reset} disabled={sending}>
                    <RotateCcw size={16} /> Start over
                  </Button>
                </div>
              </div>
            </>
          )}
        </div>
      )}

      <ConfirmDialog
        open={confirming}
        title="Send this email?"
        body={`“${subject.trim()}” goes to ${order.customerEmail} now.`}
        confirmLabel="Send"
        busy={sending}
        onConfirm={send}
        onCancel={() => setConfirming(false)}
      />
    </div>
  );
}
