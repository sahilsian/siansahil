import MenuItem, {MenuItemProps} from "@/components/menuItem/index.tsx";
import Typography from "@/components/typography";
import {Link, useRouterState} from "@tanstack/react-router";
import {lazy, useEffect, useRef, useState} from "react";
import SocialRow from "@/components/socialRow";
interface MenuProps {
    title: string;
    menuItems?: MenuItemProps[]
    backgroundColor?: string;
}

const loadMenu = () =>
    import("@/components/menu/mobileMenu.tsx").then((module) => ({ default: module.MobileMenu}))

const MobileMenu = lazy(loadMenu)

/** Pages whose header sits on the page colour with a grey rule under it (the print page's full-height hero). */
const RULED_ROUTES = new Set(["/prints_/$slug"])

const Menu = ({title, menuItems, backgroundColor="#ffffff"}:MenuProps) => {
    const [scrolled, setScrolled] = useState(false)
    const ruled = useRouterState({ select: (s) => s.matches.some((m) => RULED_ROUTES.has(m.routeId)) })
    const headerRef = useRef<HTMLElement>(null)

    useEffect(() => {
        const handleScroll = () => setScrolled(window.scrollY > 0)
        handleScroll()
        window.addEventListener("scroll", handleScroll)
        return () => window.removeEventListener("scroll", handleScroll)
    }, [])

    // The header is fixed; full-height layouts read --header-h to start below it.
    useEffect(() => {
        const header = headerRef.current
        if (!header) return
        const publish = () => document.documentElement.style.setProperty("--header-h", `${header.offsetHeight}px`)
        publish()
        const observer = new ResizeObserver(publish)
        observer.observe(header)
        return () => observer.disconnect()
    }, [menuItems])

    if (!menuItems) return null

    return (
        <header
            ref={headerRef}
            style={{
                backgroundColor: ruled ? "var(--color-surface)" : scrolled ? backgroundColor : "transparent",
                color: "var(--color-nav)",
            }}
            className={`fixed z-[1100] top-0 left-0 w-full flex items-center justify-between gap-10 px-6 lg:px-22 py-2 transition-colors duration-300 ${ruled ? "border-b border-gray-300 shadow-[0_2px_10px_rgba(0,0,0,0.12)]" : ""}`}>
            <nav className={'flex gap-10 w-full'}>
                <Link to={"/"}>
                    <Typography level={"3"} value={title}></Typography>
                </Link>
                <div className={"hidden lg:flex items-center"}>
                    <div className={" flex items-center flex-1 gap-4 mb-2"}>
                        {menuItems?.map((item) => {
                            return <MenuItem
                                key={item.id}
                                {...item}
                            ></MenuItem>
                        })}
                    </div>
                </div>
                <div>
                    <SocialRow></SocialRow>
                </div>
            </nav>
            {/*<div>*/}
            {/*    <RouterButton button={}></RouterButton>*/}
            {/*</div>*/}

            <MobileMenu menuItems={menuItems}>

            </MobileMenu>
        </header>
    )
}

export default Menu