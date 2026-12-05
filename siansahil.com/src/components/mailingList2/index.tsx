import {FormEvent, useId, useState} from "react";
import {useSite} from "@/contexts/site/siteContext.tsx";
import {subscribeToMailingList} from "@/lib/api/client.ts";

interface MailingList2Props {
    /** Placeholder in the email field (default "hello@world.com"). */
    placeholder?: string
    /** The title over the field (default: the site's notify label, "Get notified when this drops"). */
    title?: string
    className?: string
}

type Mode = "idle" | "pending" | "success" | "error"

/**
 * A compact mailing-list signup: one email input and a submit button, side by side.
 * Used under "Coming soon" on prints that aren't on sale yet.
 */
const MailingList2 = ({placeholder, title: titleProp, className = ""}: MailingList2Props) => {
    const {labels, messages} = useSite()
    const [email, setEmail] = useState("")
    const [mode, setMode] = useState<Mode>("idle")
    const disabled = mode === "pending" || mode === "success"
    const inputId = useId()
    // The title over the field (the site label was its placeholder before).
    const title = titleProp ?? labels.notifyPlaceholder ?? "Get notified when this drops"

    const submit = async (e: FormEvent<HTMLFormElement>) => {
        e.preventDefault()
        if (disabled) return
        setMode("pending")
        try {
            setMode(await subscribeToMailingList(email.trim()) ? "success" : "error")
        } catch {
            setMode("error")
        }
    }

    return (
        <div className={`w-full max-w-[28rem] space-y-2 ${className}`}>
            <label htmlFor={inputId} className="block font-serif text-[0.95rem] font-semibold text-[color:var(--color-text)]">
                {title}
            </label>
            <form onSubmit={submit} className="flex h-12 gap-2">
                <input
                    type="email"
                    required
                    value={email}
                    onChange={(e) => setEmail(e.target.value)}
                    disabled={disabled}
                    id={inputId}
                    placeholder={placeholder ?? "hello@world.com"}
                    className="min-w-0 flex-1 rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-surface)] px-4 font-serif text-[0.95rem] text-[color:var(--color-text)] outline-none disabled:opacity-50"
                />
                <button
                    type="submit"
                    disabled={disabled}
                    className="rounded-md border-2 border-[color:var(--color-text)] bg-[color:var(--color-text)] px-6 font-serif text-[1rem] font-semibold text-[color:var(--color-surface)] transition-opacity cursor-pointer hover:opacity-85 disabled:cursor-not-allowed disabled:opacity-50"
                >
                    {labels.notifySubmit ?? "Submit"}
                </button>
            </form>
            {mode === "success" && (
                <p role="status" className="font-serif text-[0.95rem] text-[var(--color-muted)]">
                    {labels.notifySuccess ?? "You're on the list — we'll let you know."}
                </p>
            )}
            {mode === "error" && (
                <p role="alert" className="font-serif text-[0.95rem] text-[var(--color-sold)]">
                    {messages.formError}
                </p>
            )}
        </div>
    )
}

export default MailingList2
