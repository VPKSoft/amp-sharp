import { closestCenter, DndContext, PointerSensor, useSensor, useSensors } from "@dnd-kit/core";
import { horizontalListSortingStrategy, SortableContext, useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { useVirtualizer } from "@tanstack/react-virtual";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useAntdToken } from "../../context/AntdThemeContext";
import type { LocalizeFunction } from "../../localization/Localization";
import type { Track } from "../../utilities/app/Library";
import type { Column } from "../../utilities/Columns";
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
    /** The shown columns from left to right. */
    columns: Column[];
    /** Receives the functions for controlling the list. */
    controls: React.Ref<TrackListControls>;
    onSort: () => void;
    onMoveColumn: (column: Column, to: Column) => void;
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
    columns,
    controls,
    onSort,
    onMoveColumn,
    onSelect,
    onPlay,
    translate,
}: TrackListProps) => {
    const scrollRef = React.useRef<HTMLDivElement | null>(null);
    const { token } = useAntdToken();
    // A click without moving sorts the list.
    const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }));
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
            <DndContext
                sensors={sensors}
                collisionDetection={closestCenter}
                onDragEnd={({ active, over }) => {
                    if (over && active.id !== over.id) {
                        onMoveColumn(active.id as Column, over.id as Column);
                    }
                }}
            >
                <SortableContext
                    items={columns}
                    strategy={horizontalListSortingStrategy}
                >
                    <div
                        id={`${id}-header`}
                        className="TrackList-header"
                    >
                        {columns.map(column => (
                            <HeaderCell
                                key={column}
                                id={`${id}-column-${column}`}
                                column={column}
                            >
                                {column === "rating" ? (
                                    <button
                                        id={`${id}-sort`}
                                        type="button"
                                        onMouseDown={keepFocus}
                                        onClick={onSort}
                                    >
                                        {translate("rating")} {sortMarks[ratingSort]}
                                    </button>
                                ) : column === "name" ? (
                                    translate("trackName")
                                ) : (
                                    <span
                                        title={translate(column === "queue" ? "queueColumn" : "alternateQueueColumn")}
                                    >
                                        {column === "queue" ? "Q" : "*"}
                                    </span>
                                )}
                            </HeaderCell>
                        ))}
                    </div>
                </SortableContext>
            </DndContext>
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
                                {columns.map(column => {
                                    switch (column) {
                                        case "name":
                                            return (
                                                <span
                                                    key={column}
                                                    className="TrackList-name"
                                                    title={track.name}
                                                >
                                                    {track.name}
                                                </span>
                                            );
                                        case "rating":
                                            return (
                                                <span
                                                    key={column}
                                                    className="TrackList-rating"
                                                >
                                                    <RatingStars
                                                        id={`${id}-rating-${track.id}`}
                                                        rating={track.rating}
                                                    />
                                                </span>
                                            );
                                        default:
                                            return (
                                                <span
                                                    key={column}
                                                    className={`TrackList-${column}`}
                                                >
                                                    {(column === "queue" ? positions : alternatePositions).get(
                                                        track.id
                                                    )}
                                                </span>
                                            );
                                    }
                                })}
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
    .TrackList-queue,
    .TrackList-alternate {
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

type HeaderCellProps = React.PropsWithChildren<{ column: Column }> & CommonProps;

/** The title of a column. It can be dragged to another place. */
const HeaderCell = ({ id, column, children }: HeaderCellProps) => {
    const { listeners, setNodeRef, transform, transition } = useSortable({ id: column });
    return (
        <span
            id={id}
            ref={setNodeRef}
            className={`TrackList-${column}`}
            style={{ transform: CSS.Translate.toString(transform), transition, touchAction: "none" }}
            {...listeners}
        >
            {children}
        </span>
    );
};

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
