import { Button, Modal } from "antd";
import classNames from "classnames";
import * as React from "react";
import { useTask } from "../../hooks/UseTask";
import type { LocalizeFunction } from "../../localization/Localization";
import { type UpdateReport, updateTags } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";
import { FileList } from "../wrappers/FileList";
import { TaskStatus } from "../wrappers/TaskStatus";

/**
 * The props for the {@link UpdateTagsPopup} component.
 */
type UpdateTagsPopupProps = {
    /** The current album. */
    albumId: number;
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Reads the tags of an album or of the whole library again. Render this only when it is needed.
 * @param param0 The component props: {@link UpdateTagsPopupProps}.
 * @returns A component.
 */
const UpdateTagsPopup = ({ className, id, albumId, onClose, translate }: UpdateTagsPopupProps) => {
    const task = useTask();
    /** `null` if the user cancelled, `undefined` if there is no result. */
    const [report, setReport] = React.useState<UpdateReport | null | undefined>(undefined);

    const start = async (album: number | null) => {
        setReport(undefined);
        setReport(await task.run(channel => updateTags(album, channel)));
    };

    return (
        <Modal
            title={translate("updateTagsTitle")}
            open
            centered
            closable={!task.running}
            keyboard={!task.running}
            mask={{ closable: false }}
            onCancel={onClose}
            footer={
                task.running
                    ? null
                    : [
                          <Button
                              key="all"
                              id={`${id}-all`}
                              onClick={() => void start(null)}
                          >
                              {translate("updateAll")}
                          </Button>,
                          <Button
                              key="album"
                              id={`${id}-album`}
                              onClick={() => void start(albumId)}
                          >
                              {translate("updateAlbum")}
                          </Button>,
                          <Button
                              key="close"
                              id={`${id}-close`}
                              type="primary"
                              onClick={onClose}
                          >
                              {translate("close")}
                          </Button>,
                      ]
            }
        >
            <div
                id={id}
                className={classNames("UpdateTagsPopup", className)}
            >
                <p>{translate("updateTagsInfo")}</p>
                <TaskStatus
                    id={`${id}-status`}
                    task={task}
                    translate={translate}
                />
                {report === null && <p>{translate("taskCancelled")}</p>}
                {report && (
                    <>
                        <p id={`${id}-updated`}>{translate("tagsUpdated", undefined, { count: report.updated })}</p>
                        <FileList
                            id={`${id}-failed`}
                            title={translate("filesWithoutTags", undefined, { count: report.failed.length })}
                            files={report.failed}
                        />
                    </>
                )}
            </div>
        </Modal>
    );
};

export { UpdateTagsPopup };
