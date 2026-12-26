import { Alert, Input, type InputRef, Modal, Radio } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { LocalizeFunction } from "../../localization/Localization";
import { createSavedQueue } from "../../utilities/app/Library";
import type { QueueKind } from "../../utilities/Keyboard";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link SaveQueuePopup} component.
 */
type SaveQueuePopupProps = {
    albumId: number;
    /** The queues that have tracks, the suggested one first. */
    kinds: QueueKind[];
    onSaved: () => void;
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Asks for a name and saves the queue with it. Render this only when it is needed.
 * @param param0 The component props: {@link SaveQueuePopupProps}.
 * @returns A component.
 */
let SaveQueuePopup = ({ className, id, albumId, kinds, onSaved, onClose, translate }: SaveQueuePopupProps) => {
    const [name, setName] = React.useState(() => new Date().toLocaleString());
    const [kind, setKind] = React.useState(kinds[0]);
    const [error, setError] = React.useState<string | null>(null);
    const inputRef = React.useRef<InputRef>(null);

    const onOk = async () => {
        if (name.trim() === "") {
            return;
        }
        try {
            await createSavedQueue(albumId, kind, name);
            onSaved();
            onClose();
        } catch (e) {
            setError(String(e));
        }
    };

    return (
        <Modal
            title={translate("saveQueueTitle")}
            open
            centered
            okText={translate("save")}
            okButtonProps={{ disabled: name.trim() === "" }}
            cancelText={translate("cancel")}
            onOk={() => void onOk()}
            onCancel={onClose}
            afterOpenChange={open => open && inputRef.current?.focus({ cursor: "all" })}
        >
            <div
                id={id}
                className={classNames("SaveQueuePopup", className)}
            >
                <Input
                    id={`${id}-name`}
                    ref={inputRef}
                    value={name}
                    aria-label={translate("queueName")}
                    onChange={event => setName(event.target.value)}
                    onPressEnter={() => void onOk()}
                />
                {kinds.length > 1 && (
                    <Radio.Group
                        id={`${id}-kind`}
                        value={kind}
                        onChange={event => setKind(event.target.value as QueueKind)}
                        options={[
                            { label: translate("mainQueue"), value: "main" },
                            { label: translate("alternateQueue"), value: "alternate" },
                        ]}
                    />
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

SaveQueuePopup = styled(SaveQueuePopup)`
    display: flex;
    flex-direction: column;
    gap: 12px;
`;

export { SaveQueuePopup };
