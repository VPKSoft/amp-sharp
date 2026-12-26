import { useVirtualizer } from "@tanstack/react-virtual";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useAntdToken } from "../../context/AntdThemeContext";
import type { LocalizeFunction } from "../../localization/Localization";
import type { Track } from "../../utilities/app/Library";
import type { Selection } from "../../utilities/Selection";
import type { CommonProps } from "../Types";
import { RatingStars } from "../wrappers/RatingStars";

/**
 * The props for the {@link TrackList} component.
 */
type TrackListProps = {
    /** The shown tracks in order. */
    tracks: Track[];
    /** The ids of the queued tracks in order. */
    queue: number[];
    alternateQueue: number[];
    selection: Selection;
    /** The id of the track that is playing. */
    currentId: number | null;
    ratingSort: RatingSort;
    /** Receives the functions for controlling the list. */
    controls: React.Ref<TrackListControls>;
    onSort: () => void;
    onSelect: (id: number, toggle: boolean, extend: boolean) => void;
    onPlay: (id: number) => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * The tracks of the album. Only the visible rows are rendered. The keys are handled by the main page.
 * @param param0 The component props: {@link TrackListProps}.
 * @returns A component.
 */
let TrackList = ({
    className,
    id,
    tracks,
    queue,
    alternateQueue,
    selection,
    currentId,
    ratingSort,
    controls,
    onSort,
    onSelect,
    onPlay,
    translate,
}: TrackListProps) => {
    const scrollRef = React.useRef<HTMLDivElement | null>(null);
    const { token } = useAntdToken();
    const positions = React.useMemo(() => getPositions(queue), [queue]);
    const alternatePositions = React.useMemo(() => getPositions(alternateQueue), [alternateQueue]);

    const virtualizer = useVirtualizer({
        count: tracks.length,
        getScrollElement: () => scrollRef.current,
        estimateSize: () => ROW_HEIGHT,
        overscan: 10,
    });

    React.useImperativeHandle(
        controls,
        () => ({
            focus: () => scrollRef.current?.focus(),
            scrollTo: (index, align) => virtualizer.scrollToIndex(index, { align }),
            getPageSize: () => Math.max(1, Math.floor((scrollRef.current?.clientHeight ?? 0) / ROW_HEIGHT) - 1),
        }),
        [virtualizer]
    );

    const colors = {
        "--row-hover": token.controlItemBgHover,
        "--row-selected": token.controlItemBgActiveHover,
        "--row-current": token.colorPrimary,
        "--row-border": token.colorBorderSecondary,
        background: token.colorBgContainer,
    } as React.CSSProperties;

    return (
        <div
            id={id}
            className={classNames("TrackList", className)}
            style={colors}
        >
            <div className="TrackList-header">
                <span className="TrackList-name">{translate("trackName")}</span>
                <button
                    id={`${id}-sort`}
                    type="button"
                    className="TrackList-rating"
                    onMouseDown={keepFocus}
                    onClick={onSort}
                >
                    {translate("rating")} {sortMarks[ratingSort]}
                </button>
                <span
                    className="TrackList-queue"
                    title={translate("queueColumn")}
                >
                    Q
                </span>
                <span
                    className="TrackList-queue"
                    title={translate("alternateQueueColumn")}
                >
                    *
                </span>
            </div>
            <div
                id={`${id}-rows`}
                ref={scrollRef}
                className="TrackList-rows"
                role="listbox"
                aria-label={translate("tracks")}
                aria-multiselectable
                aria-activedescendant={selection.focus === null ? undefined : `${id}-row-${selection.focus}`}
                tabIndex={0}
            >
                {tracks.length === 0 && <div className="TrackList-empty">{translate("noTracks")}</div>}
                <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
                    {virtualizer.getVirtualItems().map(item => {
                        const track = tracks[item.index];
                        const selected = selection.selected.has(track.id);
                        return (
                            <div
                                key={track.id}
                                id={`${id}-row-${track.id}`}
                                role="option"
                                aria-selected={selected}
                                aria-setsize={tracks.length}
                                aria-posinset={item.index + 1}
                                className={classNames("TrackList-row", {
                                    "TrackList-selected": selected,
                                    "TrackList-focused": track.id === selection.focus,
                                    "TrackList-current": track.id === currentId,
                                    "TrackList-unusable": track.state !== "ok",
                                })}
                                style={{ transform: `translateY(${item.start}px)` }}
                                onClick={event => onSelect(track.id, event.ctrlKey || event.metaKey, event.shiftKey)}
                                onDoubleClick={() => onPlay(track.id)}
                            >
                                <span
                                    className="TrackList-name"
                                    title={track.name}
                                >
                                    {track.name}
                                </span>
                                <span className="TrackList-rating">
                                    <RatingStars
                                        id={`${id}-rating-${track.id}`}
                                        rating={track.rating}
                                    />
                                </span>
                                <span className="TrackList-queue">{positions.get(track.id)}</span>
                                <span className="TrackList-queue">{alternatePositions.get(track.id)}</span>
                            </div>
                        );
                    })}
                </div>
            </div>
        </div>
    );
};

TrackList = styled(TrackList)`
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    border: 1px solid var(--row-border);
    border-radius: 6px;
    overflow: hidden;
    font-size: 14px;
    .TrackList-header,
    .TrackList-row {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 0 8px;
        height: ${() => ROW_HEIGHT}px;
        box-sizing: border-box;
    }
    .TrackList-header {
        flex: none;
        border-bottom: 1px solid var(--row-border);
        font-weight: 600;
        /* The width of the scrollbar, so that the columns are aligned. */
        padding-right: 16px;
    }
    .TrackList-header button {
        padding: 0;
        border: none;
        background: none;
        color: inherit;
        font: inherit;
        text-align: left;
        cursor: pointer;
    }
    .TrackList-rows {
        flex: 1;
        min-height: 0;
        overflow-x: hidden;
        overflow-y: scroll;
        outline: none;
    }
    .TrackList-row {
        position: absolute;
        top: 0;
        left: 0;
        width: 100%;
        cursor: default;
        user-select: none;
    }
    .TrackList-row:hover {
        background: var(--row-hover);
    }
    .TrackList-selected,
    .TrackList-selected:hover {
        background: var(--row-selected);
    }
    .TrackList-rows:focus .TrackList-focused {
        outline: 1px solid var(--row-current);
        outline-offset: -1px;
    }
    .TrackList-current {
        color: var(--row-current);
        font-weight: 600;
    }
    .TrackList-unusable {
        opacity: 0.45;
    }
    .TrackList-name {
        flex: 1;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .TrackList-rating {
        width: 90px;
        flex: none;
    }
    .TrackList-queue {
        width: 40px;
        flex: none;
        text-align: right;
        font-variant-numeric: tabular-nums;
    }
    .TrackList-empty {
        padding: 24px;
        text-align: center;
        opacity: 0.6;
    }
`;

type RatingSort = "none" | "ascending" | "descending";

type TrackListControls = {
    focus: () => void;
    scrollTo: (index: number, align: "auto" | "center" | "start") => void;
    /** The number of rows that Page Up and Page Down move. */
    getPageSize: () => number;
};

const ROW_HEIGHT = 28;
const sortMarks: Record<RatingSort, string> = { none: "", ascending: "▲", descending: "▼" };

const getPositions = (queue: number[]) => new Map(queue.map((trackId, index) => [trackId, index + 1]));

/** Clicking the header doesn't take the focus from the list. */
const keepFocus = (event: React.MouseEvent) => event.preventDefault();

export type { RatingSort, TrackListControls };
export { TrackList };
