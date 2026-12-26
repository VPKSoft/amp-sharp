import * as React from "react";
import { type Album, getAlbums, getTracks, type Track } from "../utilities/app/Library";
import { useTauriEvent } from "./UseTauriEvent";

/**
 * Keeps the albums and the tracks of the selected album up to date.
 * @param albumId The selected album.
 * @param onError Called when reading fails.
 * @returns The albums, or `null` until they are read, the tracks, and a function that shows a new rating before the tracks are read again.
 */
const useLibrary = (
    albumId: number | null,
    onError: (error: unknown) => void
): [Album[] | null, Track[], (trackIds: number[], rating: number | null) => void] => {
    const [albums, setAlbums] = React.useState<Album[] | null>(null);
    const [tracks, setTracks] = React.useState<Track[]>([]);
    const [version, setVersion] = React.useState(0);
    const reportError = React.useEffectEvent(onError);

    const onChanged = React.useCallback(() => setVersion(value => value + 1), []);
    useTauriEvent("library-changed", onChanged, onChanged);

    // biome-ignore lint/correctness/useExhaustiveDependencies: The version tells that the library has changed.
    React.useEffect(() => {
        let active = true;
        getAlbums().then(result => active && setAlbums(result), reportError);
        return () => {
            active = false;
        };
    }, [version]);

    // biome-ignore lint/correctness/useExhaustiveDependencies: The version tells that the library has changed.
    React.useEffect(() => {
        if (albumId === null) {
            setTracks([]);
            return;
        }
        let active = true;
        getTracks(albumId).then(result => active && setTracks(result), reportError);
        return () => {
            active = false;
        };
    }, [albumId, version]);

    const showRating = React.useCallback((trackIds: number[], rating: number | null) => {
        const changed = new Set(trackIds);
        setTracks(rows => rows.map(track => (changed.has(track.track_id) ? { ...track, rating } : track)));
    }, []);

    return [albums, tracks, showRating];
};

export { useLibrary };
