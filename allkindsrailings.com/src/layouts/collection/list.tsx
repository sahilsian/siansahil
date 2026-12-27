import Post from "@/components/post";
import {withRouter} from "@/decorators/withRouter";
import {Control} from "@/layouts/collection/control.tsx";
import {PageInfoProps} from "@/components/pagination";
import {ControlInterface} from "@/hooks/useControl.ts";
import NoResults from "@/components/noResults";
import {CollectionCategory} from "@/components/renderers/collectionRenderer";

interface ListProps {
    collection: any[],
    pageInfo: PageInfoProps,
    controlMachine: ControlInterface
    categories: CollectionCategory[]
    currentCollection: string
}

const PostWithRouter = withRouter(Post);

export const List = ({controlMachine, collection, categories, currentCollection}: ListProps) => {

    const returnPostCollection = (columns: 3 | 4) => {
        // A grid, not flex-wrap with calc() widths: fractional widths (very wide screens,
        // scrollbars) could round a row past 100% and drop the last card to the next line.
        return <div className={`grid relative z-index-[20] gap-6 grid-cols-1 md:grid-cols-2 ${columns === 4 ? "lg:grid-cols-4" : "lg:grid-cols-3"}`}>
            {collection.map((item) => (
                    <PostWithRouter
                        disabled={controlMachine.state.mode === "LOADING"}
                        key={item.slug}
                        slug={item.slug}
                        title={item.title}
                        clickable={true}
                        image={item.image}
                        columns={columns}
                        store={item.store}
                        availability={item.availability}
                        printSlug={item.printsAvailable ? item.printSlug : undefined}
                        hideStatus={item.hideStatus}
                        fromPrice={item.fromPrice}
                    />
                ))}
        </div>;
    }

    const renderType = () => {
        switch (controlMachine.state.view) {
            case "post":
                return returnPostCollection(3)

            case "list":
                return returnPostCollection(4)

            default:
                return returnPostCollection(3)
        }
    }

    return (
        <Control categories={categories} currentCollection={currentCollection} controlMachine={controlMachine}>
            <div key={controlMachine.state.view}>
                {collection.length === 0 && (
                    <div className={"min-h-[26.25rem]"}>
                        <NoResults />
                    </div>
                )}
                {renderType()}
            </div>
        </Control>
    )
}