import Typography from "@/components/typography";
import { FormFields } from "@/layouts/form/formFields.tsx";
import type { FormDoc } from "@/lib/api/types.ts";
import { toForm } from "@/lib/content";

/**
 * A form shown inside a page (e.g. the home page's quote request): its title, then its
 * fields, in a bordered card. Sent forms land in the dashboard's Messages, like the others.
 */
const LeadForm = ({ form }: { form: FormDoc }) => (
    <div className={"w-full max-w-[45rem] border border-[var(--color-border)] bg-[var(--color-surface)] p-6 md:p-8 shadow-[0_8px_30px_rgba(0,0,0,0.08)]"}>
        {form.title?.trim() && <Typography level={"2"} value={form.title} />}
        {form.description?.trim() && <Typography level={"p"} value={form.description} />}
        <FormFields formSchema={toForm(form)} />
    </div>
);

export default LeadForm;
