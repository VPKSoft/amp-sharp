import { Image } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useTrackImage } from "../../hooks/UseTrackImage";
import type { LocalizeFunction } from "../../localization/Localization";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link CoverImage} component.
 */
type CoverImageProps = {
    /** The track that is playing. */
    trackId: number | null;
    /** Called when the enlarged image is opened or closed. */
    onOpenChange: (open: boolean) => void;
    /** Called when the enlarged image has disappeared. */
    onClosed: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * The cover image of the track, or nothing if it doesn't have one. Clicking enlarges it.
 * @param param0 The component props: {@link CoverImageProps}.
 * @returns A component.
 */
let CoverImage = ({ className, id, trackId, onOpenChange, onClosed, translate }: CoverImageProps) => {
    const url = useTrackImage(trackId);
    const [broken, setBroken] = React.useState<string | null>(null);
    if (url === null || url === broken) {
        return null;
    }
    return (
        <div
            id={id}
            className={classNames("CoverImage", className)}
        >
            <Image
                src={url}
                alt={translate("coverImage")}
                width={SIZE}
                height={SIZE}
                preview={{
                    onOpenChange,
                    // The focus has returned to this image before this.
                    afterOpenChange: open => !open && onClosed(),
                }}
                onError={() => setBroken(url)}
            />
        </div>
    );
};

CoverImage = styled(CoverImage)`
    flex: none;
    img {
        object-fit: contain;
        border-radius: 6px;
    }
`;

const SIZE = 96;

export { CoverImage };
