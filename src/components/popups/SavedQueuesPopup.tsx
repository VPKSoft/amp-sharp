import { open } from "@tauri-apps/plugin-dialog";
import { Alert, Button, Empty, Input, Modal } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useAntdToken } from "../../context/AntdThemeContext";
import { useTask } from "../../hooks/UseTask";
import type { LocalizeFunction } from "../../localization/Localization";
import {
    type CopyReport,
    changeSavedQueue,
    copySavedQueue,
    deleteSavedQueue,
    formatDate,
    getSavedQueueItems,
    getSavedQueues,
    renameSavedQueue,
    type SavedQueue,
    type SavedQueueItem,
} from "../../utilities/app/Library";
import { type QueuePlacement, sendCommand } from "../../utilities/app/Player";
import type { CommonProps } from "../Types";
import { FileList } from "../wrappers/FileList";
import { SortableTracks } from "../wrappers/SortableTracks";
import { TaskStatus } from "../wrappers/TaskStatus";

/**
 * The props for the {@link SavedQueuesPopup} component.
 */
type SavedQueuesPopupProps = {
    albumId: number;
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Uses, changes, copies and deletes the saved queues of the album. Render this only when it is needed.
 * @param param0 The component props: {@link SavedQueuesPopupProps}.
 * @returns A component.
 */
let SavedQueuesPopup = ({ className, id, albumId, onClose, translate }: SavedQueuesPopupProps) => {
    const { token } = useAntdToken();
    const task = useTask();
    const [modal, modalContext] = Modal.useModal();
    const [queues, setQueues] = React.useState<SavedQueue[] | null>(null);
    const [selectedId, setSelectedId] = React.useState<number | null>(null);
    const [items, setItems] = React.useState<SavedQueueItem[]>([]);
    const [name, setName] = React.useState("");
    /** The tracks have changes that aren't saved. */
    const [itemsChanged, setItemsChanged] = React.useState(false);
    const [report, setReport] = React.useState<CopyReport | null>(null);
    const [error, setError] = React.useState<string | null>(null);

    const selected = queues?.find(queue => queue.id === selectedId) ?? null;
    const nameChanged = selected !== null && name.trim() !== "" && name.trim() !== selected.name;
    const changed = itemsChanged || nameChanged;

    const reload = React.useCallback(async () => {
        try {
            const result = await getSavedQueues(albumId);
            setQueues(result);
            setSelectedId(value => (result.some(queue => queue.id === value) ? value : (result[0]?.id ?? null)));
        } catch (e) {
            setError(String(e));
        }
    }, [albumId]);

    React.useEffect(() => {
        void reload();
    }, [reload]);

    const selectedName = selected?.name ?? "";
    React.useEffect(() => setName(selectedName), [selectedName]);

    React.useEffect(() => {
        setItems([]);
        setItemsChanged(false);
        setReport(null);
        if (selectedId === null) {
            return;
        }
        let active = true;
        getSavedQueueItems(selectedId).then(
            result => active && setItems(result),
            e => active && setError(String(e))
        );
        return () => {
            active = false;
        };
    }, [selectedId]);

    const onSave = async () => {
        if (selected === null) {
            return false;
        }
        setError(null);
        try {
            if (itemsChanged) {
                await changeSavedQueue(
                    selected.id,
                    items.map(item => item.track_id)
                );
                setItemsChanged(false);
            }
            if (nameChanged) {
                await renameSavedQueue(selected.id, name);
            }
            await reload();
            return true;
        } catch (e) {
            setError(String(e));
            return false;
        }
    };

    /** Runs the action, but asks first if it would lose changes. */
    const leave = async (action: () => void) => {
        const confirmed =
            !changed ||
            (await modal.confirm({
                title: translate("discardChanges"),
                okText: translate("discard"),
                okButtonProps: { danger: true },
                cancelText: translate("cancel"),
            }));
        if (confirmed) {
            action();
        }
    };

    const onUse = async (placement: QueuePlacement) => {
        // The player reads the saved tracks.
        if (selected !== null && (!changed || (await onSave()))) {
            sendCommand({ type: "queue_saved", value: [selected.id, placement] });
            onClose();
        }
    };

    const onDelete = async () => {
        if (selected === null) {
            return;
        }
        const confirmed = await modal.confirm({
            title: translate("deleteQueue", undefined, { name: selected.name }, false),
            okText: translate("delete"),
            okButtonProps: { danger: true },
            cancelText: translate("cancel"),
        });
        if (confirmed) {
            deleteSavedQueue(selected.id).then(reload, e => setError(String(e)));
        }
    };

    const onCopy = async () => {
        if (selected === null || (changed && !(await onSave()))) {
            return;
        }
        const folder = await open({ directory: true });
        if (folder !== null) {
            setReport(null);
            setReport((await task.run(channel => copySavedQueue(selected.id, folder, channel))) ?? null);
        }
    };

    const locked = selected === null || task.running;

    return (
        <Modal
            title={translate("savedQueuesTitle")}
            open
            centered
            width={820}
            closable={!task.running}
            keyboard={!task.running}
            mask={{ closable: false }}
            onCancel={() => void leave(onClose)}
            footer={[
                <Button
                    key="start"
                    id={`${id}-start`}
                    disabled={locked}
                    onClick={() => void onUse("start")}
                >
                    {translate("queueToStart")}
                </Button>,
                <Button
                    key="end"
                    id={`${id}-end`}
                    disabled={locked}
                    onClick={() => void onUse("end")}
                >
                    {translate("queueToEnd")}
                </Button>,
                <Button
                    key="load"
                    id={`${id}-load`}
                    type="primary"
                    title={translate("loadQueueInfo")}
                    disabled={locked}
                    onClick={() => void onUse("replace")}
                >
                    {translate("loadQueue")}
                </Button>,
            ]}
        >
            {modalContext}
            <div
                id={id}
                className={classNames("SavedQueuesPopup", className)}
            >
                {queues?.length === 0 ? (
                    <Empty description={translate("noSavedQueues")} />
                ) : (
                    <div className="SavedQueuesPopup-columns">
                        <div
                            id={`${id}-list`}
                            className="SavedQueuesPopup-list"
                            role="listbox"
                            aria-label={translate("savedQueuesTitle")}
                        >
                            {queues?.map(queue => (
                                <button
                                    key={queue.id}
                                    id={`${id}-queue-${queue.id}`}
                                    type="button"
                                    role="option"
                                    aria-selected={queue.id === selectedId}
                                    disabled={task.running}
                                    className="SavedQueuesPopup-queue"
                                    style={
                                        queue.id === selectedId
                                            ? { background: token.controlItemBgActiveHover }
                                            : undefined
                                    }
                                    onClick={() => {
                                        if (queue.id !== selectedId) {
                                            void leave(() => setSelectedId(queue.id));
                                        }
                                    }}
                                >
                                    <span className="SavedQueuesPopup-name">{queue.name}</span>
                                    <span className="SavedQueuesPopup-info">
                                        {queue.track_count} · {formatDate(queue.created_at)}
                                    </span>
                                </button>
                            ))}
                        </div>
                        <div className="SavedQueuesPopup-details">
                            <div className="SavedQueuesPopup-row">
                                <Input
                                    id={`${id}-name`}
                                    value={name}
                                    disabled={locked}
                                    aria-label={translate("queueName")}
                                    onChange={event => setName(event.target.value)}
                                    onPressEnter={() => void onSave()}
                                />
                                <Button
                                    id={`${id}-save`}
                                    disabled={locked || !changed}
                                    onClick={() => void onSave()}
                                >
                                    {translate("save")}
                                </Button>
                            </div>
                            <SortableTracks
                                id={`${id}-tracks`}
                                className="SavedQueuesPopup-tracks"
                                items={items}
                                onChange={value => {
                                    setItems(value);
                                    setItemsChanged(true);
                                }}
                                translate={translate}
                            />
                            <div className="SavedQueuesPopup-row">
                                <Button
                                    id={`${id}-copy`}
                                    disabled={locked}
                                    onClick={() => void onCopy()}
                                >
                                    {translate("copyFiles")}
                                </Button>
                                <Button
                                    id={`${id}-delete`}
                                    danger
                                    disabled={locked}
                                    onClick={() => void onDelete()}
                                >
                                    {translate("delete")}
                                </Button>
                            </div>
                        </div>
                    </div>
                )}
                <TaskStatus
                    id={`${id}-status`}
                    task={task}
                    translate={translate}
                />
                {report && (
                    <div id={`${id}-report`}>
                        <p>{translate("filesCopied", undefined, { count: report.copied })}</p>
                        <FileList
                            id={`${id}-existing`}
                            title={translate("filesExisting", undefined, { count: report.existing.length })}
                            files={report.existing}
                        />
                        <FileList
                            id={`${id}-failed`}
                            title={translate("filesFailed", undefined, { count: report.failed.length })}
                            files={report.failed}
                        />
                    </div>
                )}
                {error !== null && (
                    <Alert
                        type="error"
                        title={translate("operationFailed", undefined, { error }, false)}
                    />
                )}
            </div>
        </Modal>
    );
};

SavedQueuesPopup = styled(SavedQueuesPopup)`
    .SavedQueuesPopup-columns {
        display: flex;
        gap: 16px;
        height: 50vh;
    }
    .SavedQueuesPopup-list {
        flex: 2;
        min-width: 0;
        overflow-y: auto;
    }
    .SavedQueuesPopup-details {
        display: flex;
        flex-direction: column;
        flex: 3;
        min-width: 0;
        gap: 8px;
    }
    .SavedQueuesPopup-tracks {
        flex: 1;
        min-height: 0;
    }
    .SavedQueuesPopup-row {
        display: flex;
        gap: 8px;
    }
    .SavedQueuesPopup-queue {
        display: flex;
        flex-direction: column;
        width: 100%;
        padding: 6px 8px;
        border: none;
        border-radius: 6px;
        background: none;
        color: inherit;
        font: inherit;
        text-align: left;
        cursor: pointer;
    }
    .SavedQueuesPopup-name {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .SavedQueuesPopup-info {
        font-size: 12px;
        opacity: 0.7;
    }
`;

export { SavedQueuesPopup };
