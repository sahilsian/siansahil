interface  SpacerProps {
    height: string;
}

/** "10px" → "0.625rem", so gaps grow with the rest of the site on very wide screens. Other units pass through. */
const toRem = (height: string) => {
    const px = /^\s*(-?\d*\.?\d+)px\s*$/.exec(height);
    return px ? `${Number(px[1]) / 16}rem` : height;
};

const Spacer = ({height= "10px"}:SpacerProps) => {
    return (
        <div style={{height: toRem(height)}}></div>
    )
}

export default Spacer
