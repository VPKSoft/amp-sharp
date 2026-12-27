import { Button, Checkbox, Input, Modal } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useTask } from "../../hooks/UseTask";
import type { LocalizeFunction } from "../../localization/Localization";
import { changeTags, getSharedTags, type SharedTag, type TagChangeReport } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";
import { FileList } from "../wrappers/FileList";
import { TaskStatus } from "../wrappers/TaskStatus";
import { labels } from "./TrackInfoPopup";

/**
 * The props for the {@link SharedTagsPopup} component.
 */
type SharedTagsPopupProps = {
    trackIds: number[];
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Changes the tags in the files of several tracks. Render this only when it is needed.
 * @param param0 The component props: {@link SharedTagsPopupProps}.
 * @returns A component.
 */
let SharedTagsPopup = ({ className, id, trackIds, onClose, translate }: SharedTagsPopupProps) => {
    const task = useTask();
    /** The values the files have now. A tag is `null` if they differ. */
    const [tags, setTags] = React.useState<Record<SharedTag, string | null> | null>(null);
    const [unreadable, setUnreadable] = React.useState<string[]>([]);
    /** Only these are written. */
    const [changes, setChanges] = React.useState<Partial<Record<SharedTag, string>>>({});
    const [report, setReport] = React.useState<TagChangeReport | null>(null);
    const started = React.useRef(false);

    const load = React.useEffectEvent(async () => {
        const result = await task.run(channel => getSharedTags(trackIds, channel));
        if (result) {
            setTags(result.tags);
            setUnreadable(result.unreadable);
        } else if (result === null) {
            onClose();
        }
    });
    React.useEffect(() => {
        if (!started.current) {
            started.current = true;
            void load();
        }
    }, []);

    const setChange = (name: SharedTag, value: string | undefined) =>
        setChanges(({ [name]: _, ...others }) => (value === undefined ? others : { ...others, [name]: value }));

    const onSave = async () => {
        setReport(null);
        const result = await task.run(channel => changeTags(trackIds, changes, channel));
        if (result) {
            setReport(result);
            if (!result.cancelled && result.failed.length === 0) {
                setTags(value => value && { ...value, ...changes });
                setChanges({});
            }
        }
    };

    return (
        <Modal
            title={translate("sharedTagsTitle", undefined, { count: trackIds.length })}
            open
            centered
            width={640}
            closable={!task.running}
            keyboard={!task.running}
            mask={{ closable: false }}
            onCancel={onClose}
            footer={
                task.running
                    ? null
                    : [
                          <Button
                              key="save"
                              id={`${id}-save`}
                              type="primary"
                              disabled={tags === null || Object.keys(changes).length === 0}
                              onClick={() => void onSave()}
                          >
                              {translate("save")}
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
                className={classNames("SharedTagsPopup", className)}
            >
                <p>{translate("sharedTagsInfo")}</p>
                {tags && (
                    <div className="SharedTagsPopup-fields">
                        {sharedFields.map(name => (
                            <React.Fragment key={name}>
                                <Checkbox
                                    id={`${id}-change-${name}`}
                                    checked={changes[name] !== undefined}
                                    disabled={task.running}
                                    onChange={event =>
                                        setChange(name, event.target.checked ? (tags[name] ?? "") : undefined)
                                    }
                                >
                                    {translate(labels[name])}
                                </Checkbox>
                                <Input
                                    id={`${id}-${name}`}
                                    aria-label={translate(labels[name])}
                                    value={changes[name] ?? tags[name] ?? ""}
                                    placeholder={
                                        tags[name] === null && changes[name] === undefined
                                            ? translate("differentValues")
                                            : undefined
                                    }
                                    disabled={task.running}
                                    onChange={event => setChange(name, event.target.value)}
                                />
                            </React.Fragment>
                        ))}
                    </div>
                )}
                <TaskStatus
                    id={`${id}-status`}
                    task={task}
                    translate={translate}
                />
                {report && (
                    <>
                        <p id={`${id}-changed`}>
                            {translate("tagFilesChanged", undefined, { count: report.changed })}
                            {report.unchanged > 0 &&
                                ` · ${translate("tagFilesUnchanged", undefined, { count: report.unchanged })}`}
                        </p>
                        {report.cancelled && <p>{translate("tagChangeCancelled")}</p>}
                        <FileList
                            id={`${id}-failed`}
                            title={translate("filesFailed", undefined, { count: report.failed.length })}
                            files={report.failed}
                        />
                    </>
                )}
                {report === null && (
                    <FileList
                        id={`${id}-unreadable`}
                        title={translate("filesWithoutTags", undefined, { count: unreadable.length })}
                        files={unreadable}
                    />
                )}
            </div>
        </Modal>
    );
};

SharedTagsPopup = styled(SharedTagsPopup)`
    .SharedTagsPopup-fields {
        display: grid;
        grid-template-columns: max-content 1fr;
        align-items: center;
        gap: 6px 12px;
        margin: 8px 0;
    }
`;

const sharedFields: readonly SharedTag[] = [
    "artist",
    "album",
    "track_total",
    "year",
    "genre",
    "album_artist",
    "original_artist",
    "conductor",
    "comment",
    "copyright",
];

export { SharedTagsPopup };
