interface BackgroundProps {
    /** Inside a centred column (stacked layout): the line sits just left of the column, not at the page edge. */
    column?: boolean;
}

export const Background = ({column = false}: BackgroundProps) => {
    // Same 2px gap between the line and the content as the page-edge line keeps.
    const position = column ? "left-[-0.125rem]" : "left-[1.3125rem] lg:left-[5.375rem]";
    return (
        <div className={"absolute left-0 z-[0] w-full h-full "}>
            <div className={`MarginLine relative bg-[var(--color-margin-red)] opacity-[46%] w-[1px] h-[100%] sm:hidden md:hidden lg:block ${position}`}
                 style={{
                     WebkitMaskImage: 'linear-gradient(to bottom, rgba(0,0,0,0), black 20%, black 80%, rgba(0,0,0,0))',
                     WebkitMaskRepeat: 'no-repeat',
                     WebkitMaskSize: '100% 100%',
                     maskImage: 'linear-gradient(to bottom, rgba(0,0,0,0), black 20%, black 80%, rgba(0,0,0,0))',
                     maskRepeat: 'no-repeat',
                     maskSize: '100% 100%',
                 }}
            ></div>
        </div>
    )
}

export default Background