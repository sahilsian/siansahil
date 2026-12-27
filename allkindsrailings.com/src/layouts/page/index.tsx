import {PropsWithChildren} from "react";
import {Background} from "@/layouts/form/background.tsx";
import {Content} from "@/layouts/form/content.tsx";

interface PageLayoutProps extends PropsWithChildren {
    /** Omit both for a page without the typewriter heading (it keeps the same margins). */
    title?: string;
    description?: string;
    /** Leave out the red and blue margin lines (e.g. the order-complete page). */
    plain?: boolean;
}

// Standard page shell shared with Contact (form layout): grey paper background,
// red/blue margin lines, and the typewriter title + description sitting on them.
// Use this for every new page; put the page body in children.
const PageLayout = ({title, description, plain = false, children}: PageLayoutProps) => {
    return (
        <div className={"Page lg:px-22 px-6 pb-22 relative min-h-screen"}>
            {!plain && <Background></Background>}
            {title || description
                ? <Content title={title ?? ""} description={description ?? ""}></Content>
                // Same room above the body as the heading's top padding, to clear the fixed header.
                : <div className={"pt-22"}></div>}
            <div className={"z-[30] relative w-full"}>
                {children}
            </div>
        </div>
    )
}

export default PageLayout
