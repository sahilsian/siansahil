import Image, {StrapiImage} from "../../components/image"
interface BackgroundProps {
    image: StrapiImage;
    mobile?: boolean
}

export const Media = ({image, mobile}: BackgroundProps) => {
    return mobile
        // Phones and tablets: the photo spans the full width of the screen, edge to edge,
        // sitting on the bottom of the (visible) screen.
        ?   <div className="HERO_IMG flex xl:hidden absolute bottom-0 left-0 w-full h-svh z-10 flex-1">
                <div className="flex w-full h-full items-end">
                    <Image className={"block w-full h-auto"} objectFit={"contain"} image={image} />
                </div>
            </div>
        :   <div className="HERO_IMG hidden xl:flex absolute w-full h-screen z-10 flex-1">
                <div className="flex w-full h-full justify-end items-end">
                    <Image className={"h-full w-auto ml-auto"} objectFit={"contain"} image={image} />
                </div>
            </div>

};
