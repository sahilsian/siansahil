import { useState } from "react";
import { ChevronDown } from "lucide-react";
import type { FaqBlock, FaqCategory } from "@/lib/api/types.ts";
import RichText from "@/components/richText";
import { getFontStyles } from "@/components/typography/fonts.ts";
import Typography from "@/components/typography";

/** The block's categories; an older single list of questions is one unnamed category. */
export const faqCategories = (block: FaqBlock): FaqCategory[] =>
    (block.categories ?? (block.items ? [{ title: "", items: block.items }] : [])).filter((category) => category.items?.length);

/**
 * Frequently asked questions, by category: a row of categories to choose from (when
 * there's more than one), and the chosen category's questions as dropdowns.
 */
const Faq = ({ block }: { block: FaqBlock }) => {
    const categories = faqCategories(block);
    const [selected, setSelected] = useState(0);
    if (categories.length === 0) return null;
    const current = categories[Math.min(selected, categories.length - 1)];

    return (
        <div className={"max-w-[47.5rem] flex flex-col gap-6"}>
            {block.title?.trim() && <Typography level={"2"} value={block.title} />}
            {categories.length > 1 && (
                <div className={"flex flex-wrap gap-2"} role="tablist" aria-label="Question categories">
                    {categories.map((category, i) => {
                        const active = category === current;
                        return (
                            <button
                                key={`${i}-${category.title}`}
                                type="button"
                                role="tab"
                                aria-selected={active}
                                onClick={() => setSelected(i)}
                                className={`px-5 py-2 rounded-full border cursor-pointer transition-colors duration-200 ${
                                    active
                                        ? "border-[var(--color-button-bg)] bg-[var(--color-button-bg)] text-[var(--color-button-text)]"
                                        : "border-[var(--color-border)] hover:border-[var(--color-button-bg)]"
                                }`}
                            >
                                {category.title}
                            </button>
                        );
                    })}
                </div>
            )}
            <div role={categories.length > 1 ? "tabpanel" : undefined} className={"border-t border-[var(--color-border)]"}>
                {current.items.map(({ question, answer }, i) => (
                    // Native <details>: accessible, keyboard-friendly dropdown with no JS state.
                    <details key={`${current.title}-${i}-${question}`} className={"group border-b border-[var(--color-border)]"}>
                        <summary className={"flex items-center justify-between gap-4 py-4 cursor-pointer list-none [&::-webkit-details-marker]:hidden"}>
                            <span className={getFontStyles("4")}>{question}</span>
                            <ChevronDown className={"size-5 shrink-0 transition-transform duration-200 group-open:rotate-180"} aria-hidden />
                        </summary>
                        <div className={"pb-5"}>
                            <RichText richText={answer}></RichText>
                        </div>
                    </details>
                ))}
            </div>
        </div>
    );
};

export default Faq;
