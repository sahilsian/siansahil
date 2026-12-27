import {StrapiImage} from "@/components/image";
import {Tab} from "@/components/tabbedContent";
import Background from "@/layouts/product/background.tsx";
import {useSite} from "@/contexts/site/siteContext.tsx";
import {Content} from "@/layouts/product/content.tsx";
import type {ArtworkStore, Availability, PrintLink} from "@/lib/api/types.ts";
import {useEffect} from "react";
import {recordView} from "@/lib/api/client.ts";

interface ProductLayoutProps {
    type?: string;
    title: string;
    slug?: string;
    image: StrapiImage;
    images?: StrapiImage[];
    description: string;
    backgroundColor?: string;
    tabs?: Tab[];
    dateCreated?: string;
    material?: string;
    store?: ArtworkStore;
    prints?: PrintLink[];
    availability?: Availability;
    drop?: { slug: string; title: string };
}

const ProductLayout = ({ title, slug, description, image, images, tabs, dateCreated, material, backgroundColor="transparent", store, prints, availability, drop}:ProductLayoutProps) => {
    const { theme } = useSite()
    // One view of this painting's page (shown in the dashboard).
    useEffect(() => { if (slug) recordView("artwork", slug) }, [slug])
    const content = <Content slug={slug} dateCreated={dateCreated} material={material} title={title} description={description} image={image} images={images} tabs={tabs} store={store} prints={prints} availability={availability} drop={drop}></Content>

    // "stacked": one centred 1240px column (picture over text), the margin line moving with it.
    if (theme.productLayout === "stacked") {
        return (
            <div style={{backgroundColor: backgroundColor}} className={'p-6 md:px-22 py-22 relative'}>
                <div className={"relative mx-auto w-full max-w-[1240px]"}>
                    <Background column></Background>
                    {content}
                </div>
            </div>
        )
    }

    return (
        <div style={{backgroundColor: backgroundColor}} className={'p-6 md:px-22 py-22 relative'}>
            <Background></Background>
            {content}
        </div>

    )
}

export default ProductLayout
