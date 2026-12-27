import { type Channel, invoke } from "@tauri-apps/api/core";
import type { QueueKind } from "../Keyboard";
import type { NameSettings } from "./Settings";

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

type SavedQueue = {
    id: number;
    name: string;
    /** UTC in the form 2026-12-31 23:59:59. */
    created_at: string;
    track_count: number;
};

type SavedQueueItem = {
    track_id: number;
    name: string;
    state: Track["state"];
    /** Only the tracks that are in the album can be played. */
    in_album: boolean;
};

/** What the library knows about a track. A missing value is empty. */
type TrackInfo = {
    title: string;
    artist: string;
    album: string;
    track_number: string;
    year: string;
    lyrics: string;
};

/** The tags in a file. A missing tag is empty. */
type FileTags = TrackInfo & {
    album_artist: string;
    original_artist: string;
    conductor: string;
    genre: string;
    track_total: string;
    comment: string;
    copyright: string;
};

type AudioInfo = {
    format: string;
    /** In seconds. */
    duration: number;
    /** In kilobits per second. */
    bitrate: number | null;
    sample_rate: number | null;
    channels: number | null;
};

type TrackDetails = {
    path: string;
    state: Track["state"];
    info: TrackInfo;
    rating: number | null;
    played_by_user: number;
    played_by_randomize: number;
    skipped_early: number;
    /** UTC in the form 2026-12-31 23:59:59. */
    created_at: string;
    /** The user has chosen an image that is shown instead of the one in the file. */
    has_image: boolean;
    /** `null` if the file can't be read. */
    file: { tags: FileTags; audio: AudioInfo; size: number; read_only: boolean } | null;
    file_error: string | null;
};

/** The progress of a slow task. The total is `null` while the files are still being searched. */
type TaskProgress = { done: number; total: number | null };

type AddReport = {
    added: number;
    existing: number;
    unsupported: string[];
    without_tags: string[];
    unreadable: string[];
};
type UpdateReport = { updated: number; failed: string[] };
type MovedReport = {
    found: [string, string][];
    combined: [string, string][];
    ambiguous: string[];
    not_found: string[];
};

/** The tags that several tracks can share (`SharedTags` in `shared_tags.rs`). */
type SharedTag = Exclude<keyof FileTags, "title" | "track_number" | "lyrics">;
/** The values that are the same in all files, or `null` if they differ. */
type SharedTagsReport = { tags: Record<SharedTag, string | null>; unreadable: string[] };
type TagChangeReport = { changed: number; unchanged: number; failed: string[]; cancelled: boolean };
type CopyReport = { copied: number; existing: string[]; failed: string[] };

type NamePreview = {
    names: string[];
    /** Names in braces that don't mean anything. */
    unknown: string[];
};

const getAlbums = () => invoke<Album[]>("albums");
const getTracks = (albumId: number) => invoke<Track[]>("album_tracks", { albumId });
const searchTracks = (albumId: number, text: string) => invoke<number[]>("search_tracks", { albumId, text });
const renameTrack = (trackId: number, name: string) => invoke<void>("rename_track", { trackId, name });
const removeTracks = (ids: number[]) => invoke<void>("remove_tracks", { ids });
const getImportSource = () => invoke<string | null>("import_source");
const importLibrary = (source: string) => invoke<ImportReport>("import_library", { source });

const createAlbum = (name: string) => invoke<number>("create_album", { name });
const renameAlbum = (id: number, name: string) => invoke<void>("rename_album", { id, name });
const deleteAlbum = (id: number) => invoke<void>("delete_album", { id });

const getTrackDetails = (trackId: number) => invoke<TrackDetails>("track_details", { trackId });
const setTrackInfo = (trackId: number, info: TrackInfo) => invoke<void>("set_track_info", { trackId, info });
const setFileTags = (trackId: number, tags: FileTags) => invoke<void>("set_file_tags", { trackId, tags });
/** The bytes of the image. They are empty if the track doesn't have one. */
const getTrackImage = (trackId: number) => invoke<ArrayBuffer>("track_image", { trackId });
/** Sets the image from a file. `null` returns the image of the music file. */
const setTrackImage = (trackId: number, path: string | null) => invoke<void>("set_track_image", { trackId, path });

const getSavedQueues = (albumId: number) => invoke<SavedQueue[]>("saved_queues", { albumId });
const getSavedQueueItems = (id: number) => invoke<SavedQueueItem[]>("saved_queue_items", { id });
const createSavedQueue = (albumId: number, kind: QueueKind, name: string) =>
    invoke<void>("create_saved_queue", { albumId, kind, name });
const renameSavedQueue = (id: number, name: string) => invoke<void>("rename_saved_queue", { id, name });
const changeSavedQueue = (id: number, trackIds: number[]) => invoke<void>("change_saved_queue", { id, trackIds });
const deleteSavedQueue = (id: number) => invoke<void>("delete_saved_queue", { id });

/** The number of tracks in each group of the random selection, in the order of the shares. */
const getGroupSizes = () => invoke<number[]>("group_sizes");
const previewNames = (names: NameSettings) => invoke<NamePreview>("preview_names", { names });

type ProgressChannel = Channel<TaskProgress>;
/** The result is `null` if the user cancelled the task. */
const addMusic = (albumId: number, paths: string[], progress: ProgressChannel) =>
    invoke<AddReport | null>("add_music", { albumId, paths, progress });
/** Without an album, all tracks are updated. */
const updateTags = (albumId: number | null, progress: ProgressChannel) =>
    invoke<UpdateReport | null>("update_tags", { albumId, progress });
/** Checks which files exist, and returns the missing ones. */
const getMissingFiles = () => invoke<string[]>("missing_files");
const findMoved = (folder: string, progress: ProgressChannel) =>
    invoke<MovedReport | null>("find_moved", { folder, progress });
const getSharedTags = (trackIds: number[], progress: ProgressChannel) =>
    invoke<SharedTagsReport | null>("shared_tags", { trackIds, progress });
/** Writes only the given tags to the files. */
const changeTags = (trackIds: number[], changes: Partial<Record<SharedTag, string>>, progress: ProgressChannel) =>
    invoke<TagChangeReport>("change_tags", { trackIds, changes, progress });
const copySavedQueue = (id: number, folder: string, progress: ProgressChannel) =>
    invoke<CopyReport>("copy_saved_queue", { id, folder, progress });
const cancelTask = () => invoke<void>("cancel_task");

const backUp = (path: string) => invoke<void>("back_up", { path });
const restoreBackup = (path: string) => invoke<void>("restore_backup", { path });

/** Shows a time of the library in local time and in the format of the system. */
const formatDate = (utc: string) => {
    const date = new Date(`${utc.replace(" ", "T")}Z`);
    return Number.isNaN(date.getTime())
        ? utc
        : date.toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" });
};

export type {
    AddReport,
    Album,
    AudioInfo,
    CopyReport,
    FileTags,
    ImportReport,
    MovedReport,
    NamePreview,
    ProgressChannel,
    SavedQueue,
    SavedQueueItem,
    SharedTag,
    TagChangeReport,
    TaskProgress,
    Track,
    TrackDetails,
    TrackInfo,
    UpdateReport,
};
export {
    addMusic,
    backUp,
    cancelTask,
    changeSavedQueue,
    changeTags,
    copySavedQueue,
    createAlbum,
    createSavedQueue,
    deleteAlbum,
    deleteSavedQueue,
    findMoved,
    formatDate,
    getAlbums,
    getGroupSizes,
    getImportSource,
    getMissingFiles,
    getSavedQueueItems,
    getSavedQueues,
    getSharedTags,
    getTrackDetails,
    getTrackImage,
    getTracks,
    importLibrary,
    previewNames,
    removeTracks,
    renameAlbum,
    renameSavedQueue,
    renameTrack,
    restoreBackup,
    searchTracks,
    setFileTags,
    setTrackImage,
    setTrackInfo,
    updateTags,
};
