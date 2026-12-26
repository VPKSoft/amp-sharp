import { invoke } from "@tauri-apps/api/core";

type Album = {
    id: number;
    name: string;
    track_count: number;
};

/** A row of the track list. */
type Track = {
    /** Identifies the track in its album. */
    id: number;
    track_id: number;
    name: string;
    /** From 0 to 1000, or `null` if the user hasn't rated the track. */
    rating: number | null;
    state: "ok" | "missing" | "unsupported";
};

type ImportCount = { source: number; imported: number };

/** The used parts of the import report (`ImportReport` in `import.rs`). */
type ImportReport = {
    albums: ImportCount;
    tracks: ImportCount;
    saved_queues: ImportCount;
    missing: string[];
    wma: { relinked: [string, string][]; combined: [string, string][]; not_converted: string[] };
};

const getAlbums = () => invoke<Album[]>("albums");
const getTracks = (albumId: number) => invoke<Track[]>("album_tracks", { albumId });
const searchTracks = (albumId: number, text: string) => invoke<number[]>("search_tracks", { albumId, text });
const renameTrack = (trackId: number, name: string) => invoke<void>("rename_track", { trackId, name });
const removeTracks = (ids: number[]) => invoke<void>("remove_tracks", { ids });
const getImportSource = () => invoke<string | null>("import_source");
const importLibrary = (source: string) => invoke<ImportReport>("import_library", { source });

export type { Album, ImportReport, Track };
export { getAlbums, getImportSource, getTracks, importLibrary, removeTracks, renameTrack, searchTracks };
