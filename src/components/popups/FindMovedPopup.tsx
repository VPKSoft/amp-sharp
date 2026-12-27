import { open } from "@tauri-apps/plugin-dialog";
import { Alert, Button, Modal } from "antd";
import classNames from "classnames";
import * as React from "react";
import { useTask } from "../../hooks/UseTask";
import type { LocalizeFunction } from "../../localization/Localization";
import { findMoved, getMissingFiles, type MovedReport } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";
import { FileList } from "../wrappers/FileList";
import { TaskStatus } from "../wrappers/TaskStatus";

/**
 * The props for the {@link FindMovedPopup} component.
 */
type FindMovedPopupProps = {
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Looks for the missing files of the library in a folder. Render this only when it is needed.
 * @param param0 The component props: {@link FindMovedPopupProps}.
 * @returns A component.
 */
const FindMovedPopup = ({ className, id, onClose, translate }: FindMovedPopupProps) => {
    const task = useTask();
    /** `null` until the files have been checked. */
    const [missing, setMissing] = React.useState<string[] | null>(null);
    const [error, setError] = React.useState<string | null>(null);
    /** `null` if the user cancelled, `undefined` if there is no result. */
    const [report, setReport] = React.useState<MovedReport | null | undefined>(undefined);

    React.useEffect(() => {
        getMissingFiles().then(setMissing, e => setError(String(e)));
    }, []);

    const onSearch = async () => {
        const folder = await open({ directory: true });
        if (folder === null) {
            return;
        }
        setReport(undefined);
        const result = await task.run(channel => findMoved(folder, channel));
        setReport(result);
        if (result) {
            // The rest can be in another folder.
            setMissing([...result.ambiguous, ...result.not_found]);
        }
    };

    return (
        <Modal
            title={translate("findMovedTitle")}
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
                              key="search"
                              id={`${id}-search`}
                              type="primary"
                              loading={missing === null && error === null}
                              disabled={!missing?.length}
                              onClick={() => void onSearch()}
                          >
                              {translate("chooseSearchFolder")}
                          </Button>,
                          <Button
                              key="close"
                              id={`${id}-close`}
                              onClick={onClose}
                          >
                              {translate("close")}
                          </Button>,
                      ]
            }
        >
            <div
                id={id}
                className={classNames("FindMovedPopup", className)}
            >
                <p>{translate("findMovedInfo")}</p>
                {error !== null && (
                    <Alert
                        id={`${id}-error`}
                        type="error"
                        title={translate("operationFailed", undefined, { error }, false)}
                    />
                )}
                <TaskStatus
                    id={`${id}-status`}
                    task={task}
                    translate={translate}
                />
                {report === null && <p>{translate("taskCancelled")}</p>}
                {report && (
                    <>
                        <p id={`${id}-found`}>
                            {translate("movedFound", undefined, {
                                count: report.found.length + report.combined.length,
                            })}
                        </p>
                        <FileList
                            id={`${id}-combined`}
                            title={translate("movedCombined", undefined, { count: report.combined.length })}
                            files={report.combined.map(([, file]) => file)}
                        />
                        <FileList
                            id={`${id}-ambiguous`}
                            title={translate("movedAmbiguous", undefined, { count: report.ambiguous.length })}
                            files={report.ambiguous}
                        />
                    </>
                )}
                {missing?.length === 0 && <p id={`${id}-none`}>{translate("noMissingFiles")}</p>}
                {missing && !task.running && (
                    <FileList
                        id={`${id}-missing`}
                        title={translate("importMissing", undefined, { count: missing.length })}
                        files={missing}
                    />
                )}
            </div>
        </Modal>
    );
};

export { FindMovedPopup };
