import { useEffect, useState } from "react";
import { Link, useLocation, useNavigate } from "react-router";
import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, Send } from "lucide-react";
import { api, type Campaign } from "../api";
import { useSite } from "../session";
import { useToast } from "../components/Toast";
import { RichTextEditor } from "../components/RichTextEditor";
import { Alert, Button, Card, ConfirmDialog, Field, PageHeader, Spinner, TextInput, errorMessage } from "../components/ui";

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

/**
 * The email is just a subject and the editor's text. Older emails (reused from the list) may
 * have a separate heading, picture and button: fold them into the text, in the order the email
 * showed them, so everything that will be sent is in the editor.
 */
function intoBody(c: Campaign): Campaign {
  const parts = [
    c.image ? `![${c.image.alt.replace(/[[\]]/g, "")}](${c.image.url})` : "",
    c.heading.trim() ? `## ${c.heading.trim()}` : "",
    c.body.trim(),
    c.button ? `[${c.button.label.replace(/[[\]]/g, "")}](${c.button.url})` : "",
  ].filter(Boolean);
  // No preview-text box any more either, so nothing hidden is sent.
  return { ...c, preheader: "", heading: "", image: null, button: null, body: parts.join("\n\n") };
}

export function SendEmail() {
  const { site } = useSite();
  const toast = useToast();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const location = useLocation();
  const reused = (location.state as { campaign?: Campaign } | null)?.campaign;
  const [campaign, setCampaign] = useState<Campaign>(() => intoBody(reused ? { ...EMPTY, ...reused } : loadDraft(site.id) ?? EMPTY));
  const [testing, setTesting] = useState(false);
  // Where tests go; empty = your own address. Remembered on this computer.
  const [testTo, setTestTo] = useState(() => localStorage.getItem("testEmailTo") ?? "");
  const [confirming, setConfirming] = useState(false);
  const [sending, setSending] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);

  const update = (patch: Partial<Campaign>) => setCampaign((c) => ({ ...c, ...patch }));

  // Keep the draft if the tab is closed or the page left.
  useEffect(() => {
    try {
      localStorage.setItem(draftKey(site.id), JSON.stringify(campaign));
    } catch {
      /* storage full or off: the draft just isn't kept */
    }
  }, [campaign, site.id]);

  const debounced = useDebounced(campaign, 450);
  const preview = useQuery({
    queryKey: ["email-preview", site.id, debounced],
    queryFn: () => api.previewCampaign(site.id, debounced),
    placeholderData: keepPreviousData,
  });
  const recipients = preview.data?.recipients ?? 0;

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

  const ready = campaign.subject.trim() !== "" && campaign.body.trim() !== "";
  // Where the test will actually go: the box, else your account's email.
  const testGoesTo = testTo.trim() || preview.data?.testRecipient || "";
  const placeholderAddress = /@example.(com|org|net)$/i.test(testGoesTo);

  return (
    <div>
      <Link to="/mailing-list" className="mb-3 inline-flex items-center gap-1 text-sm text-stone-600 hover:text-stone-900">
        <ArrowLeft size={16} /> Mailing list
      </Link>
      <PageHeader
        title="Email your list"
        description="Write a subject and your message (add pictures anywhere in it), check the preview, send yourself a test, then send it to everyone on your mailing list."
      />

      <div className="grid items-start gap-6 xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
        <div className="space-y-5">
          <Card>
            <Field label="Subject" hint="What people see in their inbox. Keep it short.">
              {(id) => <TextInput id={id} value={campaign.subject} maxLength={200} onChange={(e) => update({ subject: e.target.value })} placeholder="New print: Sunflowers" />}
            </Field>
          </Card>

          <Card title="Message" description="Format text with the toolbar. Use the picture buttons to upload or choose an image; it goes where your cursor is.">
            <RichTextEditor value={campaign.body} onChange={(body) => update({ body })} images={{ siteId: site.id, siteUrl: site.url }} />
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
          <Field label="Send a test to" hint="Only this address gets it.">
            {(id) => (
              <div className="flex flex-wrap gap-2">
                <TextInput
                  id={id}
                  type="email"
                  className="min-w-0 flex-1"
                  placeholder="name@gmail.com"
                  value={testTo}
                  onChange={(e) => setTestTo(e.target.value)}
                />
                <Button variant="secondary" busy={testing} disabled={!ready || !testGoesTo} onClick={sendTest}>
                  Send test
                </Button>
              </div>
            )}
          </Field>
          {testGoesTo ? (
            <p className="-mt-2 text-sm text-stone-600">
              The test goes to <span className="font-medium text-stone-900">{testGoesTo}</span>
              {!testTo.trim() && " (your account's email, since the box is empty)"}.
            </p>
          ) : (
            <p className="-mt-2 text-sm text-stone-600">Type the address to send the test to.</p>
          )}
          {placeholderAddress && (
            <Alert>
              {testGoesTo} is a placeholder address that can't receive email. Type a real address in the box above.
            </Alert>
          )}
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
