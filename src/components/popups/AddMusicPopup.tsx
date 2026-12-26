import { Button, Modal } from "antd";
import classNames from "classnames";
import * as React from "react";
import { useTask } from "../../hooks/UseTask";
import type { LocalizeFunction } from "../../localization/Localization";
import { type AddReport, addMusic } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";
import { FileList } from "../wrappers/FileList";
import { TaskStatus } from "../wrappers/TaskStatus";

/**
 * The props for the {@link AddMusicPopup} component.
 */
type AddMusicPopupProps = {
    albumId: number;
    /** The files and folders to add. */
    paths: string[];
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Adds music to an album and shows the result. Render this only when it is needed.
 * @param param0 The component props: {@link AddMusicPopupProps}.
 * @returns A component.
 */
const AddMusicPopup = ({ className, id, albumId, paths, onClose, translate }: AddMusicPopupProps) => {
    const task = useTask();
    /** `null` if the user cancelled, `undefined` if there is no result. */
    const [report, setReport] = React.useState<AddReport | null | undefined>(undefined);
    const started = React.useRef(false);

    const start = React.useEffectEvent(async () => {
        setReport(await task.run(channel => addMusic(albumId, paths, channel)));
    });
    React.useEffect(() => {
        if (!started.current) {
            started.current = true;
            void start();
        }
    }, []);

    return (
        <Modal
            title={translate("addTitle")}
            open
            centered
            closable={!task.running}
            keyboard={!task.running}
            mask={{ closable: false }}
            onCancel={onClose}
            footer={
                task.running ? null : (
                    <Button
                        id={`${id}-close`}
                        type="primary"
                        onClick={onClose}
                    >
                        {translate("ok")}
                    </Button>
                )
            }
        >
            <div
                id={id}
                className={classNames("AddMusicPopup", className)}
            >
                <TaskStatus
                    id={`${id}-status`}
                    task={task}
                    translate={translate}
                />
                {report === null && <p>{translate("taskCancelled")}</p>}
                {report && (
                    <>
                        <p id={`${id}-added`}>{translate("tracksAdded", undefined, { count: report.added })}</p>
                        {report.existing > 0 && (
                            <p>{translate("tracksExisting", undefined, { count: report.existing })}</p>
                        )}
                        <FileList
                            id={`${id}-unsupported`}
                            title={translate("filesUnsupported", undefined, { count: report.unsupported.length })}
                            files={report.unsupported}
                        />
                        <FileList
                            id={`${id}-without-tags`}
                            title={translate("filesWithoutTags", undefined, { count: report.without_tags.length })}
                            files={report.without_tags}
                        />
                        <FileList
                            id={`${id}-unreadable`}
                            title={translate("filesUnreadable", undefined, { count: report.unreadable.length })}
                            files={report.unreadable}
                        />
                    </>
                )}
            </div>
        </Modal>
    );
};

export { AddMusicPopup };
