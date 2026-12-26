import { open } from "@tauri-apps/plugin-dialog";
import { Alert, Button, Modal, Spin } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { LocalizeFunction } from "../../localization/Localization";
import { getImportSource, type ImportReport, importLibrary } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link ImportPopup} component.
 */
type ImportPopupProps = {
    /** Called after the library and the settings have changed. */
    onImported: () => void;
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Imports the library of the .NET version and shows the result. Render this only when it is needed.
 * @param param0 The component props: {@link ImportPopupProps}.
 * @returns A component.
 */
let ImportPopup = ({ className, id, onImported, onClose, translate }: ImportPopupProps) => {
    const [source, setSource] = React.useState<string | null>(null);
    const [running, setRunning] = React.useState(false);
    const [error, setError] = React.useState<string | null>(null);
    const [report, setReport] = React.useState<ImportReport | null>(null);

    React.useEffect(() => {
        void getImportSource().then(setSource);
    }, []);

    const start = React.useCallback(
        async (from: string) => {
            setRunning(true);
            setError(null);
            try {
                setReport(await importLibrary(from));
                onImported();
            } catch (e) {
                setError(String(e));
            } finally {
                setRunning(false);
            }
        },
        [onImported]
    );

    const choose = React.useCallback(
        async (directory: boolean) => {
            const filters = directory ? undefined : [{ name: "Zip", extensions: ["zip"] }];
            const chosen = await open({ directory, filters });
            if (chosen !== null) {
                await start(chosen);
            }
        },
        [start]
    );

    return (
        <Modal
            title={translate(report ? "importDone" : "importTitle")}
            open
            centered
            closable={!running}
            keyboard={!running}
            mask={{ closable: false }}
            onCancel={onClose}
            footer={null}
        >
            <div
                id={id}
                className={classNames("ImportPopup", className)}
            >
                {report ? (
                    <>
                        <p id={`${id}-counts`}>
                            {translate("importCounts", undefined, {
                                tracks: report.tracks.imported,
                                albums: report.albums.imported,
                                queues: report.saved_queues.imported,
                            })}
                        </p>
                        <FileList
                            id={`${id}-converted`}
                            title={translate("importConverted", undefined, {
                                count: report.wma.relinked.length + report.wma.combined.length,
                            })}
                            files={[...report.wma.relinked, ...report.wma.combined].map(([, file]) => file)}
                        />
                        <FileList
                            id={`${id}-wma`}
                            title={translate("importWma", undefined, { count: report.wma.not_converted.length })}
                            files={report.wma.not_converted}
                        />
                        <FileList
                            id={`${id}-missing`}
                            title={translate("importMissing", undefined, { count: report.missing.length })}
                            files={report.missing}
                        />
                        <div className="ImportPopup-buttons">
                            <Button
                                id={`${id}-close`}
                                type="primary"
                                onClick={onClose}
                            >
                                {translate("ok")}
                            </Button>
                        </div>
                    </>
                ) : (
                    <Spin
                        spinning={running}
                        description={translate("importRunning")}
                    >
                        <p>{translate("importInfo")}</p>
                        {source && <p>{translate("importFound", undefined, { folder: source }, false)}</p>}
                        {error && (
                            <Alert
                                type="error"
                                title={translate("importFailed", undefined, { error }, false)}
                            />
                        )}
                        <div className="ImportPopup-buttons">
                            <Button
                                id={`${id}-backup`}
                                onClick={() => void choose(false)}
                            >
                                {translate("importBackup")}
                            </Button>
                            <Button
                                id={`${id}-folder`}
                                onClick={() => void choose(true)}
                            >
                                {translate("importFolder")}
                            </Button>
                            {source && (
                                <Button
                                    id={`${id}-start`}
                                    type="primary"
                                    onClick={() => void start(source)}
                                >
                                    {translate("importStart")}
                                </Button>
                            )}
                        </div>
                    </Spin>
                )}
            </div>
        </Modal>
    );
};

ImportPopup = styled(ImportPopup)`
    .ImportPopup-buttons {
        display: flex;
        justify-content: flex-end;
        gap: 8px;
        margin-top: 16px;
    }
    ul {
        max-height: 160px;
        overflow-y: auto;
        overflow-wrap: anywhere;
        font-size: 12px;
    }
`;

type FileListProps = {
    title: string;
    files: string[];
} & CommonProps;

/** Files that can be opened to view, or nothing if there are none. */
const FileList = ({ className, id, title, files }: FileListProps) =>
    files.length === 0 ? null : (
        <details
            id={id}
            className={className}
        >
            <summary>{title}</summary>
            <ul>
                {files.map(file => (
                    <li key={file}>{file}</li>
                ))}
            </ul>
        </details>
    );

export { ImportPopup };
