import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Mail, Paperclip, Trash2 } from "lucide-react";
import { api, type FormMessage } from "../api";
import { useSite } from "../session";
import { useToast } from "../components/Toast";
import { Alert, Button, Card, ConfirmDialog, PageHeader, Spinner, errorMessage } from "../components/ui";

const when = (iso: string) => new Date(iso).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

function fileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** "Re: Commission" with the message quoted, for the Reply link. */
function replyLink(message: FormMessage): string {
  const quoted = message.fields
    .filter((f) => f.value)
    .map((f) => `> ${f.name}: ${f.value.replaceAll("\n", "\n> ")}`)
    .join("\n");
  const params = new URLSearchParams({ subject: `Re: ${message.formTitle}`, body: `\n\n${quoted}` });
  return `mailto:${message.email}?${params.toString().replaceAll("+", "%20")}`;
}

function MessageCard({
  message,
  busy,
  onRead,
  onDelete,
}: {
  message: FormMessage;
  busy: boolean;
  onRead: (read: boolean) => void;
  onDelete: () => void;
}) {
  const { site } = useSite();
  const unread = !message.readAt;
  let section: string | undefined;
  return (
    <Card>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <p className="font-medium text-stone-900">
            {message.name ?? "No name given"}
            <span className="font-normal text-stone-600"> · {message.formTitle}</span>
          </p>
          <p className="text-sm text-stone-600">{when(message.createdAt)}</p>
        </div>
        {unread && <span className="rounded-full bg-sky-100 px-2 py-0.5 text-xs font-medium text-sky-800">New</span>}
      </div>

      <dl className="space-y-3 text-sm">
        {message.fields.map((field, i) => {
          const heading = field.section && field.section !== section ? field.section : null;
          section = field.section ?? section;
          return (
            <div key={i}>
              {heading && <p className="mb-2 mt-4 text-xs font-medium uppercase tracking-wide text-stone-500">{heading}</p>}
              <dt className="text-stone-500">{field.name}</dt>
              <dd className="whitespace-pre-line break-words text-stone-900">
                {field.attachments?.length ? (
                  <ul className="mt-1 space-y-1">
                    {field.attachments.map((file) => (
                      <li key={file.id}>
                        <a
                          href={api.messageFileUrl(site.id, message.id, file.id)}
                          target="_blank"
                          rel="noopener noreferrer"
                          className="inline-flex items-center gap-1 underline"
                        >
                          <Paperclip size={14} /> {file.filename}
                        </a>
                        <span className="text-stone-500"> · {fileSize(file.sizeBytes)}</span>
                      </li>
                    ))}
                  </ul>
                ) : (
                  field.value || <span className="text-stone-400">—</span>
                )}
              </dd>
            </div>
          );
        })}
      </dl>
      {message.pageUrl && (
        <p className="text-xs text-stone-500">
          Sent from{" "}
          <a href={message.pageUrl} target="_blank" rel="noopener noreferrer" className="underline">
            {message.pageUrl}
          </a>
        </p>
      )}

      <div className="flex flex-wrap items-center gap-2">
        {message.email && (
          <a
            href={replyLink(message)}
            onClick={() => unread && onRead(true)}
            className="inline-flex min-h-11 items-center gap-2 rounded-lg bg-stone-900 px-4 text-sm font-medium text-white hover:bg-stone-700"
          >
            <Mail size={16} /> Reply to {message.email}
          </a>
        )}
        <Button variant="secondary" disabled={busy} onClick={() => onRead(unread)}>
          {unread ? "Mark as read" : "Mark as unread"}
        </Button>
        <Button variant="ghost" disabled={busy} onClick={onDelete} aria-label="Delete message">
          <Trash2 size={16} /> Delete
        </Button>
      </div>
    </Card>
  );
}

export function Messages() {
  const { site } = useSite();
  const toast = useToast();
  const queryClient = useQueryClient();
  const queryKey = ["messages", site.id];
  const { data, isLoading, error } = useQuery({ queryKey, queryFn: () => api.messages(site.id) });
  const [busyId, setBusyId] = useState<string | null>(null);
  const [filter, setFilter] = useState<"new" | "all">("new");
  const [deleting, setDeleting] = useState<FormMessage | null>(null);

  if (isLoading) return <Spinner />;
  if (error || !data) return <Alert>{errorMessage(error)}</Alert>;

  const run = async (id: string, action: () => Promise<void>, done: string) => {
    setBusyId(id);
    try {
      await action();
      await queryClient.invalidateQueries({ queryKey });
      toast.success(done);
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusyId(null);
    }
  };

  const unread = data.messages.filter((m) => !m.readAt);
  const shown = filter === "new" ? unread : data.messages;

  return (
    <div>
      <PageHeader
        title="Messages"
        description={`From your website's contact, commission and inquiry forms. ${unread.length} new · ${data.messages.length} in total.`}
      />
      <div className="mb-5 inline-flex rounded-lg border border-stone-200 bg-white p-1" role="tablist">
        {(
          [
            ["new", "New"],
            ["all", "All messages"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={filter === id}
            onClick={() => setFilter(id)}
            className={`min-h-10 rounded-md px-4 text-sm font-medium ${filter === id ? "bg-stone-900 text-white" : "text-stone-700 hover:bg-stone-100"}`}
          >
            {label}
          </button>
        ))}
      </div>
      {shown.length === 0 ? (
        <Alert kind="info">{filter === "new" ? "No new messages." : "No messages yet. When someone sends a form on your website, it shows up here."}</Alert>
      ) : (
        <div className="space-y-4">
          {shown.map((m) => (
            <MessageCard
              key={m.id}
              message={m}
              busy={busyId === m.id}
              onRead={(read) => run(m.id, () => api.setMessageRead(site.id, m.id, read), read ? "Marked as read." : "Marked as unread.")}
              onDelete={() => setDeleting(m)}
            />
          ))}
        </div>
      )}
      <ConfirmDialog
        open={deleting !== null}
        title="Delete this message?"
        body={`The message from ${deleting?.name ?? "this sender"} and any files sent with it will be gone for good.`}
        confirmLabel="Delete"
        busy={busyId === deleting?.id}
        onConfirm={() => {
          const m = deleting;
          if (!m) return;
          run(m.id, () => api.deleteMessage(site.id, m.id), "Message deleted.").then(() => setDeleting(null));
        }}
        onCancel={() => setDeleting(null)}
      />
    </div>
  );
}
