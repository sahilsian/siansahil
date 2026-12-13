import { useState } from "react";
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Plus, Trash2 } from "lucide-react";
import { RichTextEditor } from "./RichTextEditor";
import { Alert, Button, Card, Field, TextInput } from "./ui";

export interface FaqItem {
  question: string;
  answer: string;
}

export interface FaqCategory {
  title: string;
  items: FaqItem[];
}

/** A page's FAQ block: categories of questions (older pages have one plain `items` list). */
export interface FaqBlock {
  type: "faq";
  categories?: FaqCategory[];
  items?: FaqItem[];
  [key: string]: unknown;
}

/** The block's categories; an older single list becomes one "General" category. */
export function faqCategories(block: FaqBlock): FaqCategory[] {
  if (Array.isArray(block.categories)) return block.categories;
  return Array.isArray(block.items) ? [{ title: "General", items: block.items }] : [];
}

/** The block with these categories (and no old-style `items` list). */
function withCategories(block: FaqBlock, categories: FaqCategory[]): FaqBlock {
  const { items: _old, ...rest } = block;
  return { ...rest, categories };
}

function move<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

/**
 * The FAQ: a row of categories to pick from, and the chosen category's name and
 * questions. Categories and questions can be added, renamed, reordered and removed.
 */
export function FaqEditor({
  block,
  onChange,
  title = "Questions",
}: {
  block: FaqBlock;
  onChange: (block: FaqBlock) => void;
  title?: string;
}) {
  const categories = faqCategories(block);
  const [selected, setSelected] = useState(0);
  // Bumped on add / remove / move / switching category, so each editor starts fresh.
  const [layout, setLayout] = useState(0);
  const current = Math.min(selected, Math.max(0, categories.length - 1));
  const category = categories[current];

  const update = (next: FaqCategory[], structural = false) => {
    if (structural) setLayout((n) => n + 1);
    onChange(withCategories(block, next));
  };
  const select = (i: number) => {
    setSelected(i);
    setLayout((n) => n + 1);
  };
  const setCategory = (patch: Partial<FaqCategory>, structural = false) =>
    update(
      categories.map((c, i) => (i === current ? { ...c, ...patch } : c)),
      structural,
    );
  const setItems = (items: FaqItem[], structural = false) => setCategory({ items }, structural);

  const addCategory = () => {
    update([...categories, { title: "", items: [{ question: "", answer: "" }] }], true);
    setSelected(categories.length);
  };
  const removeCategory = () => {
    const count = category.items.length;
    const name = category.title.trim() || `category ${current + 1}`;
    const what = count ? ` and its ${count} question${count === 1 ? "" : "s"}` : "";
    if (!window.confirm(`Remove "${name}"${what}? It goes once you save.`)) return;
    update(
      categories.filter((_, i) => i !== current),
      true,
    );
    setSelected(Math.max(0, current - 1));
  };
  const moveCategory = (to: number) => {
    update(move(categories, current, to), true);
    setSelected(to);
  };

  return (
    <Card title={title} description="Group questions into categories. Visitors pick a category to see its questions.">
      <div className="flex flex-wrap gap-2" role="tablist" aria-label="FAQ categories">
        {categories.map((c, i) => (
          <button
            key={i}
            type="button"
            role="tab"
            aria-selected={i === current}
            onClick={() => select(i)}
            className={`min-h-10 rounded-full border px-4 text-sm font-medium ${
              i === current ? "border-stone-900 bg-stone-900 text-white" : "border-stone-300 bg-white text-stone-800 hover:bg-stone-50"
            }`}
          >
            {c.title.trim() || "Untitled"} <span className="opacity-70">({c.items.length})</span>
          </button>
        ))}
        <Button variant="secondary" onClick={addCategory}>
          <Plus size={16} /> Add category
        </Button>
      </div>

      {!category ? (
        <Alert kind="info">No categories yet. Add one to start writing questions.</Alert>
      ) : (
        <div className="space-y-4 rounded-lg border border-stone-200 p-4">
          <div className="flex flex-wrap items-end gap-3">
            <div className="min-w-[14rem] flex-1">
              <Field label="Category name">
                {(id) => (
                  <TextInput
                    id={id}
                    value={category.title}
                    placeholder="e.g. Prints, Commissions, Shipping"
                    onChange={(e) => setCategory({ title: e.target.value })}
                  />
                )}
              </Field>
            </div>
            <div className="flex gap-1">
              <Button
                variant="ghost"
                title="Move left"
                aria-label="Move category left"
                disabled={current === 0}
                onClick={() => moveCategory(current - 1)}
              >
                <ArrowLeft size={16} />
              </Button>
              <Button
                variant="ghost"
                title="Move right"
                aria-label="Move category right"
                disabled={current === categories.length - 1}
                onClick={() => moveCategory(current + 1)}
              >
                <ArrowRight size={16} />
              </Button>
              <Button variant="ghost" onClick={removeCategory}>
                <Trash2 size={16} /> Remove category
              </Button>
            </div>
          </div>

          {category.items.length === 0 && <p className="text-sm text-stone-600">No questions in this category yet.</p>}
          {category.items.map((item, i) => (
            <div key={`${current}-${i}-${layout}`} className="space-y-3 border-t border-stone-200 pt-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-sm font-semibold text-stone-800">Question {i + 1}</span>
                <div className="flex gap-1">
                  <Button
                    variant="ghost"
                    title="Move up"
                    aria-label={`Move question ${i + 1} up`}
                    disabled={i === 0}
                    onClick={() => setItems(move(category.items, i, i - 1), true)}
                  >
                    <ArrowUp size={16} />
                  </Button>
                  <Button
                    variant="ghost"
                    title="Move down"
                    aria-label={`Move question ${i + 1} down`}
                    disabled={i === category.items.length - 1}
                    onClick={() => setItems(move(category.items, i, i + 1), true)}
                  >
                    <ArrowDown size={16} />
                  </Button>
                  <Button
                    variant="ghost"
                    aria-label={`Remove question ${i + 1}`}
                    onClick={() => {
                      const name = item.question.trim() || `question ${i + 1}`;
                      if (window.confirm(`Remove "${name}"? It goes once you save.`)) {
                        setItems(
                          category.items.filter((_, n) => n !== i),
                          true,
                        );
                      }
                    }}
                  >
                    <Trash2 size={16} /> Remove
                  </Button>
                </div>
              </div>
              <Field label="Question">
                {(id) => (
                  <TextInput
                    id={id}
                    value={item.question}
                    onChange={(e) => setItems(category.items.map((q, n) => (n === i ? { ...q, question: e.target.value } : q)))}
                  />
                )}
              </Field>
              <Field label="Answer">
                {(id) => (
                  <RichTextEditor
                    id={id}
                    value={item.answer}
                    onChange={(answer) => setItems(category.items.map((q, n) => (n === i ? { ...q, answer } : q)))}
                  />
                )}
              </Field>
            </div>
          ))}
          <div>
            <Button variant="secondary" onClick={() => setItems([...category.items, { question: "", answer: "" }], true)}>
              <Plus size={16} /> Add question
            </Button>
          </div>
        </div>
      )}
    </Card>
  );
}
