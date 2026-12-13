import { Fragment, useEffect, useMemo, useState } from "react";
import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError, type DocType, type DocumentWithData } from "../api";
import { useSite } from "../session";
import {
  collectFields,
  getAt,
  groupFields,
  setAt,
  type Path,
  type TextField,
} from "../lib/fields";
import { RichTextEditor } from "../components/RichTextEditor";
import { useToast } from "../components/Toast";
import {
  Alert,
  Button,
  Card,
  Field,
  PageHeader,
  SaveBar,
  Spinner,
  TextArea,
  TextInput,
  errorMessage,
} from "../components/ui";

export interface DocRef {
  type: DocType;
  key: string;
  /** Heading shown above this document's fields when a screen edits several. */
  title: string;
}

const refId = (r: { type: string; key: string }) => `${r.type}/${r.key}`;

/** The documents to load, plus any forms they use (contact form, mailing list, ...). */
async function loadDocuments(
  siteId: string,
  refs: DocRef[],
): Promise<{ ref: DocRef; doc: DocumentWithData }[]> {
  const loaded: { ref: DocRef; doc: DocumentWithData }[] = [];
  const seen = new Set<string>();
  const load = async (ref: DocRef, optional: boolean) => {
    if (seen.has(refId(ref))) return;
    seen.add(refId(ref));
    try {
      loaded.push({ ref, doc: await api.document(siteId, ref.type, ref.key) });
    } catch (e) {
      if (!(optional && e instanceof ApiError && e.status === 404)) throw e;
    }
  };

  for (const ref of refs) await load(ref, false);
  for (const { doc } of [...loaded]) {
    const data = doc.data as any;
    const formIds = new Set<string>();
    for (const block of data.blocks ?? [])
      if (typeof block?.formId === "string") formIds.add(block.formId);
    if (typeof data.mailing?.formId === "string")
      formIds.add(data.mailing.formId);
    for (const id of formIds) {
      await load(
        {
          type: "form",
          key: id,
          title:
            id === data.mailing?.formId ? "Mailing list form" : `Form: ${id}`,
        },
        true,
      );
    }
  }
  return loaded;
}

function FieldEditor({
  field,
  onChange,
}: {
  field: TextField;
  onChange: (value: string) => void;
}) {
  return (
    <Field label={field.label}>
      {(id) =>
        field.kind === "rich" ? (
          <RichTextEditor id={id} value={field.value} onChange={onChange} />
        ) : field.kind === "multiline" ? (
          <TextArea
            id={id}
            value={field.value}
            onChange={(e) => onChange(e.target.value)}
          />
        ) : (
          <TextInput
            id={id}
            value={field.value}
            onChange={(e) => onChange(e.target.value)}
          />
        )
      }
    </Field>
  );
}

type FaqItem = { question: string; answer: string };

/** A FAQ block's question list on a page: ["blocks", n, "items"]. */
const faqListOf = (doc: unknown, blockIndex: number): Path | null =>
  getAt(doc, ["blocks", blockIndex, "type"]) === "faq"
    ? ["blocks", blockIndex, "items"]
    : null;

/** For a field inside a FAQ question: its list, and which question it is. */
function faqItemOf(
  doc: unknown,
  path: Path,
): { list: Path; index: number } | null {
  const [first, block, items, index] = path;
  if (
    first !== "blocks" ||
    typeof block !== "number" ||
    items !== "items" ||
    typeof index !== "number"
  )
    return null;
  const list = faqListOf(doc, block);
  return list ? { list, index } : null;
}

/** Move, remove and add buttons for a FAQ's questions. */
function QuestionControls({
  index,
  count,
  onMove,
  onRemove,
}: {
  index: number;
  count: number;
  onMove: (to: number) => void;
  onRemove: () => void;
}) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-stone-200 pt-4 first:border-t-0 first:pt-0">
      <span className="text-sm font-semibold text-stone-800">
        Question {index + 1}
      </span>
      <div className="flex gap-1">
        <Button
          variant="ghost"
          aria-label={`Move question ${index + 1} up`}
          title="Move up"
          disabled={index === 0}
          onClick={() => onMove(index - 1)}
        >
          <ArrowUp size={16} />
        </Button>
        <Button
          variant="ghost"
          aria-label={`Move question ${index + 1} down`}
          title="Move down"
          disabled={index === count - 1}
          onClick={() => onMove(index + 1)}
        >
          <ArrowDown size={16} />
        </Button>
        <Button
          variant="ghost"
          aria-label={`Remove question ${index + 1}`}
          title="Remove"
          onClick={onRemove}
        >
          <Trash2 size={16} /> Remove
        </Button>
      </div>
    </div>
  );
}

export function TextEditor({
  title,
  description,
  refs,
}: {
  title?: string;
  description?: string;
  refs: DocRef[];
}) {
  const { site } = useSite();
  const queryClient = useQueryClient();
  const toast = useToast();
  const queryKey = ["text-editor", site.id, ...refs.map(refId)];
  const { data, isLoading, error } = useQuery({
    queryKey,
    queryFn: () => loadDocuments(site.id, refs),
  });

  // Edited copies, by document id.
  const [drafts, setDrafts] = useState<Record<string, Record<string, unknown>>>(
    {},
  );
  const [saving, setSaving] = useState(false);
  // Bumped when questions are added, removed or moved, so their editors start fresh.
  const [layout, setLayout] = useState(0);
  const [message, setMessage] = useState<{
    kind: "error" | "success";
    text: string;
  } | null>(null);

  useEffect(() => {
    setDrafts({});
    setMessage(null);
  }, [site.id, refs.map(refId).join()]);

  const dirtyIds = useMemo(
    () =>
      (data ?? [])
        .filter(
          ({ ref, doc }) =>
            drafts[refId(ref)] &&
            JSON.stringify(drafts[refId(ref)]) !== JSON.stringify(doc.data),
        )
        .map(({ ref }) => refId(ref)),
    [data, drafts],
  );
  const dirty = dirtyIds.length > 0;

  useEffect(() => {
    if (!dirty) return;
    const warn = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [dirty]);

  if (isLoading) return <Spinner />;
  if (error || !data) return <Alert>{errorMessage(error)}</Alert>;

  const save = async () => {
    setSaving(true);
    setMessage(null);
    try {
      for (const { ref, doc } of data) {
        const id = refId(ref);
        if (!dirtyIds.includes(id)) continue;
        await api.saveDocument(
          site.id,
          ref.type,
          ref.key,
          drafts[id],
          doc.version,
        );
      }
      await queryClient.invalidateQueries({ queryKey });
      setDrafts({});
      (toast.success(
        "Saved. Changes appear on the website within about a minute.",
      ),
        setMessage({
          kind: "success",
          text: "Saved. Changes appear on the website within about a minute.",
        }));
    } catch (e) {
      // Keep what was saved; reload versions so a retry works.
      await queryClient.invalidateQueries({ queryKey });
      (toast.error(errorMessage(e)),
        setMessage({ kind: "error", text: errorMessage(e) }));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div>
      {title && <PageHeader title={title} description={description} />}
      <div className="space-y-6">
        {data.map(({ ref, doc }) => {
          const id = refId(ref);
          const current = drafts[id] ?? doc.data;
          const groups = groupFields(collectFields(ref.type, current));
          const editList = (
            list: Path,
            change: (items: FaqItem[]) => FaqItem[],
          ) => {
            setMessage(null);
            setLayout((n) => n + 1);
            setDrafts((d) => {
              const base = d[id] ?? doc.data;
              return {
                ...d,
                [id]: setAt(
                  base,
                  list,
                  change([...((getAt(base, list) as FaqItem[]) ?? [])]),
                ),
              };
            });
          };
          const addButton = (list: Path) => (
            <Button
              variant="secondary"
              onClick={() =>
                editList(list, (items) => [
                  ...items,
                  { question: "", answer: "" },
                ])
              }
            >
              <Plus size={16} /> Add question
            </Button>
          );
          // FAQ blocks with no questions left still get a card to add one.
          const emptyFaqs = ((current as any).blocks ?? [])
            .map((_: unknown, i: number) => faqListOf(current, i))
            .filter(
              (list: Path | null): list is Path =>
                list !== null &&
                ((getAt(current, list) as unknown[]) ?? []).length === 0,
            );
          return (
            <div key={id} className="space-y-4">
              {data.length > 1 && (
                <h2 className="pt-2 text-lg font-semibold text-stone-800">
                  {ref.title}
                </h2>
              )}
              {groups.length === 0 && (
                <Alert kind="info">There's no editable text here.</Alert>
              )}
              {groups.map((group) => (
                <Card key={group.section} title={group.section}>
                  {group.fields.map((field, i) => {
                    const faq = faqItemOf(current, field.path);
                    const count = faq
                      ? ((getAt(current, faq.list) as unknown[]) ?? []).length
                      : 0;
                    const firstOfItem =
                      faq &&
                      faqItemOf(current, group.fields[i - 1]?.path ?? [])
                        ?.index !== faq.index;
                    const lastOfGroup = faq && i === group.fields.length - 1;
                    return (
                      <Fragment key={`${field.id}#${layout}`}>
                        {firstOfItem && (
                          <QuestionControls
                            index={faq.index}
                            count={count}
                            onMove={(to) =>
                              editList(faq.list, (items) => {
                                const [item] = items.splice(faq.index, 1);
                                items.splice(to, 0, item);
                                return items;
                              })
                            }
                            onRemove={() => {
                              const question =
                                (getAt(current, [
                                  ...faq.list,
                                  faq.index,
                                  "question",
                                ]) as string) || `question ${faq.index + 1}`;
                              if (
                                window.confirm(
                                  `Remove "${question}"? It goes once you save.`,
                                )
                              ) {
                                editList(faq.list, (items) =>
                                  items.filter((_, n) => n !== faq.index),
                                );
                              }
                            }}
                          />
                        )}
                        <FieldEditor
                          field={field}
                          onChange={(value) => {
                            setMessage(null);
                            setDrafts((d) => ({
                              ...d,
                              [id]: setAt(d[id] ?? doc.data, field.path, value),
                            }));
                          }}
                        />
                        {lastOfGroup && <div>{addButton(faq.list)}</div>}
                      </Fragment>
                    );
                  })}
                </Card>
              ))}
              {emptyFaqs.map((list: Path) => (
                <Card
                  key={list.join(".")}
                  title="Questions"
                  description="No questions yet."
                >
                  <div>{addButton(list)}</div>
                </Card>
              ))}
            </div>
          );
        })}
      </div>
      <SaveBar
        dirty={dirty}
        saving={saving}
        onSave={save}
        onDiscard={() => {
          setDrafts({});
          setLayout((n) => n + 1);
          setMessage(null);
        }}
        message={
          message ? (
            <span
              className={
                message.kind === "error" ? "text-red-700" : "text-green-700"
              }
            >
              {message.text}
            </span>
          ) : undefined
        }
      />
    </div>
  );
}
