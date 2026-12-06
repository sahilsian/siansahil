import MenuItem, {MenuItemProps} from "@/components/menuItem";
import Screen from "@/components/screen"
import Typography from "@/components/typography";
import Mailing from "@/components/mailing";
import type {FormProps} from "@/hooks/useFormControl.ts";
import MapCredit from "@/layouts/drop/credit.tsx";
interface FooterProps {
    backgroundColor?: string,
    menuItems?: MenuItemProps[],
    title: string,
    description: string
    /** Omitted when the tenant has no mailing list. */
    mailingForm?: FormProps | null
}

interface CategoryGroup {
    category: string;
    items: MenuItemProps[];
}

const Footer = ( {backgroundColor, menuItems, title, description, mailingForm}:FooterProps) => {

    if (!menuItems) return null

    const sortByCategory = (accumulator:CategoryGroup[], currentValue:MenuItemProps ) => {
        // Destructure category
        const { category } = currentValue;
        let group = accumulator.find((group) => group.category == category)
        if(!group) {
            group = { category, items: [currentValue] };
            accumulator.push(group)
        } else {
            group.items.push(currentValue)
        }
        return accumulator;
    }

    const groupedMenu = menuItems.reduce<CategoryGroup[]>(sortByCategory, [])

    return (
        <Screen backgroundColor={backgroundColor}>
            <div className={"w-full"}>
                <div className={""}>
                    {mailingForm && <Mailing form={mailingForm}></Mailing>}
                </div>

                <footer className={"flex  px-6 lg:px-22 py-12 gap-x-20 gap-y-4 flex-wrap"}>
                    <div className={"flex-1 min-w-[18.75rem] "}>
                        <Typography level={"2"} value={title}></Typography>
                        <Typography level={"p"} value={description}></Typography>
                    </div>

                    <div className={"w-full flex-2 flex gap-10 justify-between flex-wrap"}>
                        {groupedMenu.map((group) => {
                            return (
                                <div key={group.category} className={"min-w-[18.75rem] lg:min-w-[0rem]"}>
                                    <Typography level={"3"} value={group.category}></Typography>
                                    {group.items.map((item) => {
                                        return <div key={item.id} className={"mb-2"}>
                                            <MenuItem {...item}></MenuItem>
                                        </div>
                                    })}
                                </div>
                            )
                        })}
                    </div>
                </footer>
                {/* The Drops map's credit line (Drops pages only). */}
                <MapCredit />
            </div>
        </Screen>

    )
}

export default Footer