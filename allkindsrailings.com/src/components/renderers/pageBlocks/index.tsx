import type { Block, FormDoc } from "@/lib/api/types.ts";
import Image from "@/components/image";
import RichText from "@/components/richText";
import Col from "@/components/col";
import Faq from "@/components/faq";
import ProjectGallery from "@/components/projectGallery";
import LeadForm from "@/components/leadForm";

/**
 * Renders the content blocks of a page document (inside PageLayout, or under the
 * home page's hero). colHeight: Col blocks' height when they don't set one.
 */
const PageBlocks = ({ blocks, colHeight = "auto", forms = {} }: { blocks: Block[]; colHeight?: "screen" | "auto"; /** The page's forms (page.included.forms), for form blocks. */ forms?: Record<string, FormDoc> }) => (
    <div className={"flex flex-col gap-10"}>
        {blocks.map((block, index) => {
            switch (block.type) {
                case "col":
                    return <Col key={index} block={block} defaultHeight={colHeight} />;
                case "imageText": {
                    const image = (
                        <div className={"w-full max-w-[26.25rem] lg:max-w-none lg:flex-1 lg:basis-0 lg:min-w-0"}>
                            <Image className={"w-full h-auto"} image={block.image}></Image>
                        </div>
                    );
                    return (
                        <div key={index} className={`flex flex-col gap-10 lg:items-start ${block.imagePosition === "end" ? "lg:flex-row-reverse" : "lg:flex-row"}`}>
                            {image}
                            <div className={"flex-1 lg:basis-0 lg:min-w-0 flex flex-col gap-6"}>
                                <RichText richText={block.body}></RichText>
                            </div>
                        </div>
                    );
                }
                case "faq":
                    return (
                        <section key={index} id={block.anchor || undefined} className={"scroll-mt-24"}>
                            <Faq block={block} />
                        </section>
                    );
                case "gallery":
                    return (
                        <section key={index} id={block.anchor || undefined} className={"scroll-mt-24"}>
                            <ProjectGallery block={block} />
                        </section>
                    );
                case "form": {
                    const form = forms[block.formId];
                    if (!form) return null;
                    return (
                        <section key={index} id={block.anchor || undefined} className={"scroll-mt-24 flex justify-center"}>
                            <LeadForm form={form} />
                        </section>
                    );
                }
                case "richText":
                    return (
                        <div key={index} className={"max-w-[47.5rem] flex flex-col gap-4"}>
                            <RichText richText={block.body}></RichText>
                        </div>
                    );
                default:
                    // Blocks with their own routes/layouts (hero, collection, printClub)
                    // aren't rendered inside a generic page.
                    return null;
            }
        })}
    </div>
);

export default PageBlocks;
