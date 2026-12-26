import { exit } from "@tauri-apps/plugin-process";
import { Input, type InputRef, Modal, Select } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useAntdToken } from "../../context/AntdThemeContext";
import { useIdle } from "../../hooks/UseIdle";
import { useLibrary } from "../../hooks/UseLibrary";
import { useTauriEvent } from "../../hooks/UseTauriEvent";
import type { LocalizeFunction } from "../../localization/Localization";
import { removeTracks, renameTrack, searchTracks, type Track } from "../../utilities/app/Library";
import type { NotificationType } from "../../utilities/app/Notify";
import {
    getFileName,
    getPlayerState,
    type PlayerNotice,
    type PlayerState,
    sendCommand,
} from "../../utilities/app/Player";
import { getKeyAction, type KeyAction, type KeyContext } from "../../utilities/Keyboard";
import {
    clickRow,
    emptySelection,
    moveSelection,
    selectAfterRemoval,
    selectAll,
    selectOne,
} from "../../utilities/Selection";
import { ImportPopup } from "../popups/ImportPopup";
import { RenamePopup } from "../popups/RenamePopup";
import type { CommonProps } from "../Types";
import { PlayerBar } from "./PlayerBar";
import { StatusBar } from "./StatusBar";
import { type RatingSort, TrackList, type TrackListControls } from "./TrackList";
import { Visualizer } from "./Visualizer";

/**
 * The props for the {@link MainPage} component.
 */
type MainPageProps = {
    showVisualizer: boolean;
    /** A popup of the application is open, so the shortcuts aren't used. */
    popupVisible: boolean;
    notification: (type: NotificationType, title: string, duration?: number) => void;
    /** Called after an import has changed the settings. */
    onSettingsChanged: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * The player and the tracks of the selected album.
 * @param param0 The component props: {@link MainPageProps}.
 * @returns A component.
 */
let MainPage = ({
    className,
    id,
    showVisualizer,
    popupVisible,
    notification,
    onSettingsChanged,
    translate,
}: MainPageProps) => {
    const reportError = React.useCallback(
        (error: unknown) =>
            notification("error", translate("libraryError", undefined, { error: String(error) }, false), 10),
        [notification, translate]
    );
    const player = usePlayer(reportError, notice => showNotice(notice, notification, translate));
    const albumId = player?.album_id ?? null;
    const [albums, tracks, showRating] = useLibrary(albumId, reportError);

    const [search, setSearch] = React.useState("");
    const [matches, setMatches] = React.useState<ReadonlySet<number> | null>(null);
    const [view, setView] = React.useState<View>("all");
    const [ratingSort, setRatingSort] = React.useState<RatingSort>("none");
    const [selection, setSelection] = React.useState(emptySelection);
    /** A track to select and scroll to when the list shows it. */
    const [target, setTarget] = React.useState<number | null>(null);
    const [renamed, setRenamed] = React.useState<Track | null>(null);
    const [importClosed, setImportClosed] = React.useState(false);
    const [importing, setImporting] = React.useState(false);
    const [modal, modalContext] = Modal.useModal();
    const [confirming, setConfirming] = React.useState(false);
    const idle = useIdle(IDLE_SECONDS);
    const { token } = useAntdToken();

    const searchRef = React.useRef<InputRef>(null);
    const listRef = React.useRef<TrackListControls>(null);
    const focusList = React.useCallback(() => listRef.current?.focus(), []);

    // The import stays open to show its result when the library isn't empty anymore.
    const importVisible = importing || (albums?.length === 0 && !importClosed);
    React.useEffect(() => {
        if (importVisible) {
            setImporting(true);
        }
    }, [importVisible]);

    const queue = player?.queue ?? noIds;
    const alternateQueue = player?.alternate_queue ?? noIds;
    const current = player?.current ?? null;
    const currentId = current?.album_track_id ?? null;

    // biome-ignore lint/correctness/useExhaustiveDependencies: The result can change when the tracks change.
    React.useEffect(() => {
        const text = search.trim();
        if (text === "" || albumId === null) {
            setMatches(null);
            return;
        }
        let active = true;
        searchTracks(albumId, text).then(ids => active && setMatches(new Set(ids)), reportError);
        return () => {
            active = false;
        };
    }, [search, albumId, tracks, reportError]);

    // When nobody is using the window, the search doesn't hide the playing track.
    const shown = React.useMemo(
        () => getShownTracks(tracks, idle ? null : matches, view, queue, alternateQueue, ratingSort),
        [tracks, idle, matches, view, queue, alternateQueue, ratingSort]
    );
    const rows = React.useMemo(() => shown.map(track => track.id), [shown]);
    /** Tracks that are hidden by the search aren't changed, even if they were selected before it. */
    const selected = React.useMemo(
        () => shown.filter(track => selection.selected.has(track.id)),
        [shown, selection.selected]
    );
    const selectedTrackIds = React.useMemo(() => selected.map(track => track.track_id), [selected]);

    const scrollTo = React.useEffectEvent((trackId: number | null, align: "auto" | "center") => {
        const index = trackId === null ? -1 : rows.indexOf(trackId);
        if (index >= 0) {
            listRef.current?.scrollTo(index, align);
        }
    });

    // biome-ignore lint/correctness/useExhaustiveDependencies: A new result is shown from its start.
    React.useEffect(() => {
        if (rows.length > 0 && target === null) {
            listRef.current?.scrollTo(0, "start");
        }
    }, [matches, view, ratingSort, albumId]);

    const wasIdle = React.useRef(false);
    React.useEffect(() => {
        if (idle) {
            scrollTo(currentId, "center");
        } else if (wasIdle.current) {
            scrollTo(selection.focus, "center");
        }
        wasIdle.current = idle;
    }, [idle, currentId, selection.focus]);

    React.useEffect(() => {
        if (target !== null && rows.includes(target)) {
            setSelection(selectOne(target));
            setTarget(null);
            scrollTo(target, "center");
        }
    }, [target, rows]);

    const showAll = React.useCallback(() => {
        setSearch("");
        setView("all");
    }, []);

    const onShowCurrent = React.useCallback(() => {
        if (currentId !== null) {
            if (!rows.includes(currentId)) {
                showAll();
            }
            setTarget(currentId);
            focusList();
        }
    }, [currentId, focusList, rows, showAll]);

    const onToggleQueue = React.useCallback(() => {
        setView(value => (value === "queue" ? "all" : "queue"));
    }, []);

    const onSort = React.useCallback(() => setRatingSort(value => nextSort[value]), []);

    const onSelect = React.useCallback(
        (trackId: number, toggle: boolean, extend: boolean) => {
            setSelection(value => clickRow(value, rows, trackId, toggle, extend));
        },
        [rows]
    );

    const onPlay = React.useCallback((value: number) => sendCommand({ type: "play", value }), []);

    const onRate = React.useCallback(
        (trackIds: number[], rating: number | null) => {
            sendCommand({ type: "set_rating", value: [trackIds, rating] });
            showRating(trackIds, rating);
        },
        [showRating]
    );

    const onRename = React.useCallback(
        (track: Track, name: string) => {
            renameTrack(track.track_id, name).catch(reportError);
        },
        [reportError]
    );

    const onRemove = React.useCallback(async () => {
        const ids = selected.map(track => track.id);
        setConfirming(true);
        const confirmed = await modal.confirm({
            title: translate("removeTracks", undefined, { count: ids.length }),
            content: translate("removeTracksInfo"),
            okText: translate("remove"),
            okButtonProps: { danger: true },
            cancelText: translate("cancel"),
        });
        setConfirming(false);
        if (confirmed) {
            setSelection(selectAfterRemoval(selection, rows));
            removeTracks(ids).catch(reportError);
        }
    }, [modal, reportError, rows, selected, selection, translate]);

    const runAction = (action: KeyAction) => {
        const ids = selected.map(track => track.id);
        switch (action.type) {
            case "move": {
                const steps = { row: 1, page: listRef.current?.getPageSize() ?? 1, all: rows.length };
                const moved = moveSelection(selection, rows, action.direction * steps[action.by], action.extend);
                setSelection(moved);
                scrollTo(moved.focus, "auto");
                focusList();
                break;
            }
            case "selectAll":
                setSelection(selectAll(selection, rows));
                break;
            case "focusList":
                if (selected.length === 0 && rows.length > 0) {
                    setSelection(selectOne(rows[0]));
                }
                focusList();
                break;
            case "play":
                if (selection.focus !== null && rows.includes(selection.focus)) {
                    onPlay(selection.focus);
                }
                break;
            case "togglePause":
                sendCommand({ type: "toggle_pause" });
                break;
            case "seek":
                sendCommand({ type: "seek_by", value: action.seconds });
                break;
            case "toggleQueue":
            case "putFirst":
            case "moveInQueue": {
                if (ids.length > 0) {
                    const edit =
                        action.type === "moveInQueue"
                            ? (`move_to_${action.to}` as const)
                            : action.type === "putFirst"
                              ? "put_first"
                              : "toggle";
                    sendCommand({ type: "edit_queue", value: [action.queue, edit, ids] });
                }
                break;
            }
            case "scrambleQueue":
                sendCommand({ type: "edit_queue", value: ["main", "scramble", ids] });
                break;
            case "clearQueue":
                sendCommand({ type: "edit_queue", value: ["main", "clear", []] });
                break;
            case "stashQueue":
                sendCommand({ type: "stash_queue" });
                break;
            case "popStash":
                sendCommand({ type: "pop_stash" });
                break;
            case "toggleQueueView":
                onToggleQueue();
                break;
            case "toggleAlternateQueueView":
                setView(value => (value === "alternate" ? "all" : "alternate"));
                break;
            case "showAll":
                showAll();
                break;
            case "startSearch":
                setSearch(action.text);
                searchRef.current?.focus({ cursor: "end" });
                break;
            case "clearSearch":
                setSearch("");
                searchRef.current?.focus();
                break;
            case "focusSearch":
                searchRef.current?.focus({ cursor: "all" });
                break;
            case "rename":
                setRenamed(shown.find(track => track.id === selection.focus) ?? null);
                break;
            case "remove":
                if (ids.length > 0) {
                    void onRemove();
                }
                break;
            case "quit":
                void exit(0);
                break;
            case "block":
                break;
        }
    };

    const popupOpen = popupVisible || importVisible || renamed !== null || confirming;
    const wasPopupOpen = React.useRef(false);
    React.useEffect(() => {
        if (wasPopupOpen.current && !popupOpen) {
            focusList();
        }
        wasPopupOpen.current = popupOpen;
    }, [focusList, popupOpen]);

    const onKeyDown = React.useEffectEvent((event: KeyboardEvent) => {
        // Writing a character with several keys isn't finished yet.
        if (event.isComposing) {
            return;
        }
        const action = getKeyAction(event, popupOpen ? "input" : getKeyContext(event.target, `${id}-search`));
        if (action !== null) {
            event.preventDefault();
            runAction(action);
        }
    });
    React.useEffect(() => {
        const listener = (event: KeyboardEvent) => onKeyDown(event);
        window.addEventListener("keydown", listener);
        return () => window.removeEventListener("keydown", listener);
    }, []);

    if (player === null) {
        return null;
    }

    const trackName = current && (tracks.find(track => track.id === currentId)?.name ?? getFileName(current.path));

    return (
        <div
            id={id}
            className={classNames("MainPage", className)}
            style={{ color: token.colorText }}
        >
            {modalContext}
            <PlayerBar
                id={`${id}-player`}
                player={player}
                trackName={trackName}
                selectedTrackIds={selectedTrackIds}
                queueShown={view === "queue"}
                onToggleQueue={onToggleQueue}
                onShowCurrent={onShowCurrent}
                onRate={onRate}
                onDone={focusList}
                translate={translate}
            />
            <div className="MainPage-filters">
                <Select
                    id={`${id}-album`}
                    className="MainPage-album"
                    aria-label={translate("album")}
                    options={albums ?? []}
                    fieldNames={{ label: "name", value: "id" }}
                    value={albumId}
                    onChange={value => {
                        if (value !== null) {
                            sendCommand({ type: "select_album", value });
                            focusList();
                        }
                    }}
                />
                <Input
                    id={`${id}-search`}
                    ref={searchRef}
                    allowClear
                    autoComplete="off"
                    spellCheck={false}
                    placeholder={translate("searchTracks")}
                    aria-label={translate("searchTracks")}
                    value={search}
                    onChange={event => setSearch(event.target.value)}
                />
            </div>
            <TrackList
                id={`${id}-tracks`}
                tracks={shown}
                queue={queue}
                alternateQueue={alternateQueue}
                selection={selection}
                currentId={currentId}
                ratingSort={ratingSort}
                controls={listRef}
                onSort={onSort}
                onSelect={onSelect}
                onPlay={onPlay}
                translate={translate}
            />
            {showVisualizer && <Visualizer id={`${id}-visualizer`} />}
            <StatusBar
                id={`${id}-status`}
                player={player}
                shown={shown.length}
                total={tracks.length}
                translate={translate}
            />
            {renamed && (
                <RenamePopup
                    id={`${id}-rename`}
                    track={renamed}
                    onRename={onRename}
                    onClose={() => setRenamed(null)}
                    translate={translate}
                />
            )}
            {importVisible && (
                <ImportPopup
                    id={`${id}-import`}
                    onImported={onSettingsChanged}
                    onClose={() => {
                        setImporting(false);
                        setImportClosed(true);
                    }}
                    translate={translate}
                />
            )}
        </div>
    );
};

MainPage = styled(MainPage)`
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    padding: 0 12px;
    gap: 8px;
    .MainPage-filters {
        display: flex;
        gap: 8px;
    }
    .MainPage-album {
        width: 220px;
        flex: none;
    }
`;

/** The tracks that are shown: the whole album or a queue in its playing order. */
type View = "all" | "queue" | "alternate";

/** The old version used the same time. */
const IDLE_SECONDS = 30;
/** Always the same array, so that an empty queue doesn't look like a change. */
const noIds: number[] = [];
const nextSort: Record<RatingSort, RatingSort> = { none: "ascending", ascending: "descending", descending: "none" };

/** The state of the player, or `null` until it has started. */
const usePlayer = (onError: (error: unknown) => void, onNotice: (notice: PlayerNotice) => void) => {
    const [player, setPlayer] = React.useState<PlayerState | null>(null);
    useTauriEvent<PlayerState>("player-state", setPlayer, () => {
        // An event that comes first is newer.
        getPlayerState().then(state => setPlayer(newer => newer ?? state), onError);
    });
    useTauriEvent<PlayerNotice>("player-notice", onNotice);
    return player;
};

const showNotice = (notice: PlayerNotice, notification: MainPageProps["notification"], translate: LocalizeFunction) => {
    switch (notice.type) {
        case "track_failed": {
            const { path, error } = notice.value;
            notification("warning", translate("trackFailed", undefined, { file: getFileName(path), error }, false));
            break;
        }
        case "too_many_failures":
            notification("error", translate("tooManyFailures", undefined, { count: notice.value }), 0);
            break;
        case "nothing_to_play":
            notification("info", translate("nothingToPlay"));
            break;
        case "seek_failed":
            notification("warning", translate("seekFailed"));
            break;
        case "output_lost":
            notification("warning", translate("outputLost", undefined, { error: notice.value }, false));
            break;
        case "library_error":
            notification("error", translate("libraryError", undefined, { error: notice.value }, false), 10);
            break;
        case "quit":
            break;
    }
};

const getShownTracks = (
    tracks: Track[],
    matches: ReadonlySet<number> | null,
    view: View,
    queue: number[],
    alternateQueue: number[],
    ratingSort: RatingSort
) => {
    const found = matches ? tracks.filter(track => matches.has(track.id)) : tracks;
    if (view !== "all") {
        const byId = new Map(found.map(track => [track.id, track]));
        return (view === "queue" ? queue : alternateQueue).flatMap(trackId => byId.get(trackId) ?? []);
    }
    if (ratingSort === "none") {
        return found;
    }
    const direction = ratingSort === "ascending" ? 1 : -1;
    // Tracks without a rating are last in both directions.
    return [...found].sort((a, b) => {
        if (a.rating === null || b.rating === null) {
            return Number(a.rating === null) - Number(b.rating === null);
        }
        return (a.rating - b.rating) * direction;
    });
};

const getKeyContext = (target: EventTarget | null, searchId: string): KeyContext => {
    if (!(target instanceof HTMLElement)) {
        return "list";
    }
    if (target.id === searchId) {
        return "search";
    }
    if (target.closest("input, textarea, [role=combobox], [role=menu], [role=menubar]")) {
        return "input";
    }
    // The stars of the rating are also changed with the arrow keys.
    if (target.closest("[role=slider], [role=radiogroup], .ant-rate")) {
        return "slider";
    }
    return target.closest("button, a") ? "button" : "list";
};

export { MainPage };
