import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, ImagePlus, Send, Trash2 } from "lucide-react";
import { api, type Artwork, type Campaign, type Print } from "../api";
import { useSite } from "../session";
import { useToast } from "../components/Toast";
import { RichTextEditor } from "../components/RichTextEditor";
import { ImageLibraryButton } from "../components/ImageLibrary";
import { prepareImage, previewUrl } from "../lib/images";
import { formatMoney } from "../lib/money";
import { Alert, Button, Card, ConfirmDialog, Field, PageHeader, Select, Spinner, TextInput, errorMessage } from "../components/ui";

const EMPTY: Campaign = { subject: "", preheader: "", heading: "", body: "", image: null, button: null };

const draftKey = (siteId: string) => `dashboard.emailDraft.${siteId}`;

function loadDraft(siteId: string): Campaign | null {
  try {
    const raw = localStorage.getItem(draftKey(siteId));
    return raw ? { ...EMPTY, ...(JSON.parse(raw) as Partial<Campaign>) } : null;
  } catch {
    return null;
  }
}

/** Wait until typing pauses before asking the server for a new preview. */
function useDebounced<T>(value: T, ms: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), ms);
    return () => window.clearTimeout(timer);
  }, [value, ms]);
  return debounced;
}

/** A ready-made email about one print, to edit before sending. */
function printEmail(print: Print, artwork: Artwork | undefined, currency: string): Campaign {
  const title = artwork?.title ?? print.title;
  const image = print.images[0] ?? artwork?.images[0];
  const size = `${print.size.width} × ${print.size.height} in`;
  const edition = print.editionSize ? `Limited edition of ${print.editionSize}` : "Open edition";
  const price = formatMoney(print.priceCents, print.currency ?? currency);
  const comingSoon = !!print.comingSoon;
  return {
    subject: comingSoon ? `Coming soon: ${title}` : `New print: ${title}`,
    preheader: print.editionSize ? `${print.title}, only ${print.editionSize} copies.` : `${print.title}, ${size}.`,
    heading: title,
    body: [
      comingSoon
        ? `A new print of **${title}** is on its way, and you're hearing about it first.`
        : `A new print of **${title}** is out now, and you're hearing about it first.`,
      `- ${print.title}\n- ${size}\n- ${edition}\n- ${price}`,
      comingSoon ? "I'll email you again the moment it's available." : "Thank you for following along.",
    ].join("\n\n"),
    image: image ? { url: image.url, alt: image.alternativeText || title } : null,
    button: { label: comingSoon ? "See the print" : "Shop the drop", url: `/prints/${print.slug}` },
  };
}

export function SendEmail() {
  const { site } = useSite();
  const toast = useToast();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const location = useLocation();
  const reused = (location.state as { campaign?: Campaign } | null)?.campaign;
  const [campaign, setCampaign] = useState<Campaign>(() => (reused ? { ...EMPTY, ...reused } : loadDraft(site.id) ?? EMPTY));
  const [printSlug, setPrintSlug] = useState("");
  const [testing, setTesting] = useState(false);
  // Where tests go; empty = your own address. Remembered on this computer.
  const [testTo, setTestTo] = useState(() => localStorage.getItem("testEmailTo") ?? "");
  const [confirming, setConfirming] = useState(false);
  const [sending, setSending] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);

  const update = (patch: Partial<Campaign>) => setCampaign((c) => ({ ...c, ...patch }));

  // Keep the draft if the tab is closed or the page left.
  useEffect(() => {
    try {
      localStorage.setItem(draftKey(site.id), JSON.stringify(campaign));
    } catch {
      /* storage full or off: the draft just isn't kept */
    }
  }, [campaign, site.id]);

  const prints = useQuery({ queryKey: ["prints", site.id], queryFn: () => api.prints(site.id), enabled: site.features?.prints !== false });
  const artworks = useQuery({ queryKey: ["artworks", site.id], queryFn: () => api.artworks(site.id) });
  const bySlug = useMemo(() => new Map((artworks.data?.artworks ?? []).map((a) => [a.slug, a])), [artworks.data]);

  const debounced = useDebounced(campaign, 450);
  const preview = useQuery({
    queryKey: ["email-preview", site.id, debounced],
    queryFn: () => api.previewCampaign(site.id, debounced),
    placeholderData: keepPreviousData,
  });
  const recipients = preview.data?.recipients ?? 0;

  const choosePrint = (slug: string) => {
    setPrintSlug(slug);
    const print = prints.data?.prints.find((p) => p.slug === slug);
    if (print) setCampaign(printEmail(print, bySlug.get(print.painting), prints.data?.currency ?? "CAD"));
  };

  const upload = async (files: FileList | null) => {
    const file = files?.[0];
    if (!file) return;
    setUploading(true);
    try {
      const { blob, name } = await prepareImage(file);
      const image = await api.uploadImage(site.id, blob, name);
      update({ image: { url: image.url, alt: campaign.heading || "" } });
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setUploading(false);
      if (fileInput.current) fileInput.current.value = "";
    }
  };

  const sendTest = async () => {
    setErrorText(null);
    setTesting(true);
    try {
      const address = testTo.trim();
      localStorage.setItem("testEmailTo", address);
      const { to } = await api.sendTestCampaign(site.id, campaign, address || undefined);
      toast.success(`Test sent to ${to}.`);
    } catch (e) {
      setErrorText(errorMessage(e));
      toast.error(errorMessage(e));
    } finally {
      setTesting(false);
    }
  };

  const send = async () => {
    setErrorText(null);
    setSending(true);
    try {
      const result = await api.sendCampaign(site.id, campaign);
      const summary = result.failed
        ? `Sent to ${result.recipients} people; ${result.failed} couldn't be sent.`
        : `Sent to ${result.recipients} ${result.recipients === 1 ? "person" : "people"}.`;
      result.failed ? toast.error(summary) : toast.success(summary);
      localStorage.removeItem(draftKey(site.id));
      await queryClient.invalidateQueries({ queryKey: ["campaigns", site.id] });
      navigate("/mailing-list");
    } catch (e) {
      setErrorText(errorMessage(e));
      toast.error(errorMessage(e));
      setConfirming(false);
    } finally {
      setSending(false);
    }
  };

  const ready = campaign.subject.trim() !== "" && (campaign.heading.trim() !== "" || campaign.body.trim() !== "");

  return (
    <div>
      <Link to="/mailing-list" className="mb-3 inline-flex items-center gap-1 text-sm text-stone-600 hover:text-stone-900">
        <ArrowLeft size={16} /> Mailing list
      </Link>
      <PageHeader
        title="Email your list"
        description="Write an email, check the preview, send yourself a test, then send it to everyone on your mailing list."
      />

      <div className="grid items-start gap-6 xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
        <div className="space-y-5">
          {site.features?.prints !== false && (prints.data?.prints.length ?? 0) > 0 && (
            <Card title="Start from a print" description="Fills in the email from a print: picture, details and a button to its page. You can change everything after.">
              <Field label="Print">
                {(id) => (
                  <Select id={id} value={printSlug} onChange={(e) => choosePrint(e.target.value)}>
                    <option value="">Choose a print…</option>
                    {prints.data?.prints.map((p) => (
                      <option key={p.slug} value={p.slug}>
                        {(bySlug.get(p.painting)?.title ?? p.painting) + " · " + p.title}
                        {p.comingSoon ? " (coming soon)" : p.soldOut ? " (sold out)" : ""}
                      </option>
                    ))}
                  </Select>
                )}
              </Field>
            </Card>
          )}

          <Card title="Inbox">
            <Field label="Subject" hint="What people see in their inbox. Keep it short.">
              {(id) => <TextInput id={id} value={campaign.subject} maxLength={200} onChange={(e) => update({ subject: e.target.value })} placeholder="New print: Sunflowers" />}
            </Field>
            <Field label="Preview text" hint="The grey line shown after the subject in most inboxes. Optional.">
              {(id) => <TextInput id={id} value={campaign.preheader} maxLength={300} onChange={(e) => update({ preheader: e.target.value })} />}
            </Field>
          </Card>

          <Card title="Picture" description="One large picture at the top of the email.">
            {campaign.image ? (
              <div className="space-y-3">
                <img src={previewUrl(campaign.image.url, site.url)} alt="" className="max-h-72 w-full rounded-lg bg-stone-100 object-contain" />
                <Field label="Picture description (for screen readers)">
                  {(id) => (
                    <TextInput id={id} value={campaign.image?.alt ?? ""} onChange={(e) => campaign.image && update({ image: { ...campaign.image, alt: e.target.value } })} />
                  )}
                </Field>
              </div>
            ) : (
              <p className="text-sm text-stone-500">No picture.</p>
            )}
            <div className="flex flex-wrap gap-2">
              <Button variant="secondary" busy={uploading} onClick={() => fileInput.current?.click()}>
                <ImagePlus size={18} /> {uploading ? "Uploading…" : "Upload"}
              </Button>
              <ImageLibraryButton
                siteId={site.id}
                siteUrl={site.url}
                current={[]}
                onPick={(images) => images[0] && update({ image: { url: images[0].url, alt: images[0].alternativeText || campaign.heading } })}
              />
              {campaign.image && (
                <Button variant="ghost" className="text-red-700" onClick={() => update({ image: null })}>
                  <Trash2 size={18} /> Remove
                </Button>
              )}
              <input ref={fileInput} type="file" accept="image/jpeg,image/png,image/webp,image/heic,image/heif" hidden onChange={(e) => upload(e.target.files)} />
            </div>
          </Card>

          <Card title="Message">
            <Field label="Heading">
              {(id) => <TextInput id={id} value={campaign.heading} maxLength={300} onChange={(e) => update({ heading: e.target.value })} />}
            </Field>
            <div className="space-y-1.5">
              <p className="text-sm font-medium text-stone-800">Text</p>
              <RichTextEditor value={campaign.body} onChange={(body) => update({ body })} images={{ siteId: site.id, siteUrl: site.url }} />
            </div>
          </Card>

          <Card title="Button" description="A button under the text, e.g. to the print's page.">
            {campaign.button ? (
              <>
                <Field label="Button text">
                  {(id) => (
                    <TextInput id={id} value={campaign.button?.label ?? ""} maxLength={60} onChange={(e) => campaign.button && update({ button: { ...campaign.button, label: e.target.value } })} />
                  )}
                </Field>
                <Field label="Link" hint="A page on your site like /prints/sunflowers, or a full web address.">
                  {(id) => (
                    <TextInput id={id} value={campaign.button?.url ?? ""} onChange={(e) => campaign.button && update({ button: { ...campaign.button, url: e.target.value } })} />
                  )}
                </Field>
                <div>
                  <Button variant="ghost" className="text-red-700" onClick={() => update({ button: null })}>
                    <Trash2 size={18} /> Remove button
                  </Button>
                </div>
              </>
            ) : (
              <div>
                <Button variant="secondary" onClick={() => update({ button: { label: "Shop the drop", url: "/prints" } })}>
                  Add a button
                </Button>
              </div>
            )}
          </Card>
        </div>

        <div className="space-y-4 xl:sticky xl:top-4">
          <Card
            title="Preview"
            description={
              preview.data?.subject ? (
                <>
                  Subject: <span className="font-medium text-stone-800">{preview.data.subject}</span>
                </>
              ) : (
                "How the email will look."
              )
            }
          >
            {preview.isLoading ? (
              <Spinner />
            ) : preview.error ? (
              <Alert>{errorMessage(preview.error)}</Alert>
            ) : (
              <iframe
                title="Email preview"
                srcDoc={preview.data?.html ?? ""}
                sandbox=""
                className="h-[70vh] w-full rounded-lg border border-stone-200 bg-white"
              />
            )}
          </Card>

          {errorText && <Alert>{errorText}</Alert>}
          <Field label="Send a test to" hint="Only this address gets it. Leave empty to use your own.">
            {(id) => (
              <div className="flex flex-wrap gap-2">
                <TextInput
                  id={id}
                  type="email"
                  className="min-w-0 flex-1"
                  placeholder={preview.data?.testRecipient ?? "you@gmail.com"}
                  value={testTo}
                  onChange={(e) => setTestTo(e.target.value)}
                />
                <Button variant="secondary" busy={testing} disabled={!ready} onClick={sendTest}>
                  Send test
                </Button>
              </div>
            )}
          </Field>
          <div className="flex flex-wrap gap-2">
            <Button busy={sending} disabled={!ready || recipients === 0} onClick={() => setConfirming(true)}>
              <Send size={16} /> Send to {recipients} {recipients === 1 ? "person" : "people"}
            </Button>
          </div>
          {recipients === 0 && preview.data && <p className="text-sm text-stone-500">No one is on your mailing list yet.</p>}
        </div>
      </div>

      <ConfirmDialog
        open={confirming}
        title="Are you sure?"
        body={
          <>
            “{campaign.subject.trim()}” will be emailed to{" "}
            <strong>
              {recipients} {recipients === 1 ? "person" : "people"}
            </strong>{" "}
            on your mailing list. It can't be unsent, so send yourself a test first if you haven't.
          </>
        }
        confirmLabel={`Yes, send to ${recipients} ${recipients === 1 ? "person" : "people"}`}
        busy={sending}
        onConfirm={send}
        onCancel={() => setConfirming(false)}
      />
    </div>
  );
}
