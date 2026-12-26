import {
    closestCenter,
    DndContext,
    type DragEndEvent,
    KeyboardSensor,
    PointerSensor,
    useSensor,
    useSensors,
} from "@dnd-kit/core";
import {
    arrayMove,
    SortableContext,
    sortableKeyboardCoordinates,
    useSortable,
    verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { IconProp } from "@fortawesome/fontawesome-svg-core";
import { faGripVertical, faXmark } from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { Button } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { LocalizeFunction } from "../../localization/Localization";
import type { SavedQueueItem } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link SortableTracks} component.
 */
type SortableTracksProps = {
    items: SavedQueueItem[];
    onChange: (items: SavedQueueItem[]) => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Tracks that can be dragged to another place or removed. With the keyboard, Space picks up a track and the arrow keys
 * move it.
 * @param param0 The component props: {@link SortableTracksProps}.
 * @returns A component.
 */
let SortableTracks = ({ className, id, items, onChange, translate }: SortableTracksProps) => {
    const sensors = useSensors(
        useSensor(PointerSensor),
        useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates })
    );
    const ids = items.map(item => item.track_id);

    const onDragEnd = ({ active, over }: DragEndEvent) => {
        if (over && active.id !== over.id) {
            onChange(arrayMove(items, ids.indexOf(Number(active.id)), ids.indexOf(Number(over.id))));
        }
    };

    return (
        <div
            id={id}
            className={classNames("SortableTracks", className)}
        >
            <DndContext
                sensors={sensors}
                collisionDetection={closestCenter}
                onDragEnd={onDragEnd}
            >
                <SortableContext
                    items={ids}
                    strategy={verticalListSortingStrategy}
                >
                    {items.map((item, index) => (
                        <SortableTrack
                            key={item.track_id}
                            id={`${id}-${item.track_id}`}
                            item={item}
                            position={index + 1}
                            onRemove={() => onChange(items.filter(other => other !== item))}
                            translate={translate}
                        />
                    ))}
                </SortableContext>
            </DndContext>
        </div>
    );
};

SortableTracks = styled(SortableTracks)`
    overflow-x: hidden;
    overflow-y: auto;
    .SortableTracks-row {
        display: flex;
        align-items: center;
        gap: 8px;
        height: 30px;
    }
    .SortableTracks-handle {
        padding: 4px;
        border: none;
        background: none;
        color: inherit;
        opacity: 0.6;
        cursor: grab;
        touch-action: none;
    }
    .SortableTracks-position {
        width: 32px;
        text-align: right;
        font-variant-numeric: tabular-nums;
    }
    .SortableTracks-name {
        flex: 1;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .SortableTracks-unusable {
        opacity: 0.45;
    }
`;

type SortableTrackProps = {
    item: SavedQueueItem;
    position: number;
    onRemove: () => void;
    translate: LocalizeFunction;
} & CommonProps;

const SortableTrack = ({ id, item, position, onRemove, translate }: SortableTrackProps) => {
    const { attributes, listeners, setNodeRef, transform, transition } = useSortable({ id: item.track_id });
    const usable = item.in_album && item.state === "ok";
    return (
        <div
            id={id}
            ref={setNodeRef}
            className="SortableTracks-row"
            style={{ transform: CSS.Translate.toString(transform), transition }}
        >
            <button
                type="button"
                className="SortableTracks-handle"
                {...attributes}
                {...listeners}
                aria-label={item.name}
            >
                <FontAwesomeIcon icon={faGripVertical as IconProp} />
            </button>
            <span className="SortableTracks-position">{position}</span>
            <span
                className={classNames("SortableTracks-name", { "SortableTracks-unusable": !usable })}
                title={item.in_album ? item.name : `${item.name} (${translate("notInAlbum")})`}
            >
                {item.name}
            </span>
            <Button
                size="small"
                type="text"
                aria-label={`${translate("remove")} ${item.name}`}
                icon={<FontAwesomeIcon icon={faXmark as IconProp} />}
                onClick={onRemove}
            />
        </div>
    );
};

export { SortableTracks };
