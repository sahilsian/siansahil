export const Background = () => {
    return (
        <div className={"absolute left-0 z-[0] w-full h-full "}>
            <div className={"MarginLine relative bg-[var(--color-margin-red)] opacity-[46%] w-[1px] h-[calc(100%+50px)] top-[-3.125rem] left-[1.5625rem] lg:left-[5.375rem]"}
                 style={{
                     WebkitMaskImage:
                         "linear-gradient(to bottom, black 0%, black 80%, rgba(0,0,0,0) 100%)",
                     WebkitMaskRepeat: "no-repeat",
                     WebkitMaskSize: "100% 100%",
                     maskImage:
                         "linear-gradient(to bottom, black 0%, black 80%, rgba(0,0,0,0) 100%)",
                     maskRepeat: "no-repeat",
                     maskSize: "100% 100%",
                 }}
            ></div>
            <div className={"MarginLine absolute bg-[var(--color-margin-blue)] opacity-[46%] w-[100%] h-[1px] top-[7.625rem]  lg:top-[8.375rem]"}></div>
            <div className={"MarginLine absolute bg-[var(--color-margin-blue)] opacity-[46%]  w-[100%] h-[1px] top-[10.125rem] sm:top-[10.5rem] lg:top-[11.5rem] "}></div>
        </div>
    )
}

export default Background