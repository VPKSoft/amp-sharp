import * as React from "react";
import { getTrackImage } from "../utilities/app/Library";
import { useTauriEvent } from "./UseTauriEvent";

/**
 * Reads the cover image of a track.
 * @param trackId The track, or `null` if there is none.
 * @returns The address of the image, or `null` if the track doesn't have one.
 */
const useTrackImage = (trackId: number | null) => {
    const [url, setUrl] = React.useState<string | null>(null);
    const [version, setVersion] = React.useState(0);
    useTauriEvent<number>("track-image-changed", changed => {
        if (changed === trackId) {
            setVersion(value => value + 1);
        }
    });

    // biome-ignore lint/correctness/useExhaustiveDependencies: The version tells that the image has changed.
    React.useEffect(() => {
        let active = true;
        let created: string | null = null;
        const show = (data: ArrayBuffer | null) => {
            if (active) {
                created = data && data.byteLength > 0 ? URL.createObjectURL(new Blob([data])) : null;
                setUrl(created);
            }
        };
        if (trackId === null) {
            show(null);
        } else {
            getTrackImage(trackId).then(show, () => show(null));
        }
        return () => {
            active = false;
            if (created !== null) {
                URL.revokeObjectURL(created);
            }
        };
    }, [trackId, version]);

    return url;
};

export { useTrackImage };
