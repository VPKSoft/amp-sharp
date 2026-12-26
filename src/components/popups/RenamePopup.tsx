import { Input, type InputRef, Modal } from "antd";
import classNames from "classnames";
import * as React from "react";
import type { LocalizeFunction } from "../../localization/Localization";
import type { Track } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link RenamePopup} component.
 */
type RenamePopupProps = {
    /** The track to rename. */
    track: Track;
    onRename: (track: Track, name: string) => void;
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Asks for a new name for a track. Render this only when it is needed.
 * @param param0 The component props: {@link RenamePopupProps}.
 * @returns A component.
 */
const RenamePopup = ({ className, id, track, onRename, onClose, translate }: RenamePopupProps) => {
    const [name, setName] = React.useState(track.name);
    const inputRef = React.useRef<InputRef>(null);

    const onOk = React.useCallback(() => {
        // The shown name can come from the tags. Accepting it doesn't make it the user's own name.
        if (name.trim() !== track.name) {
            onRename(track, name);
        }
        onClose();
    }, [name, onClose, onRename, track]);

    const onOpenChange = React.useCallback((open: boolean) => {
        if (open) {
            inputRef.current?.focus({ cursor: "all" });
        }
    }, []);

    return (
        <Modal
            title={translate("renameTrack")}
            open
            centered
            okText={translate("ok")}
            cancelText={translate("cancel")}
            onOk={onOk}
            onCancel={onClose}
            afterOpenChange={onOpenChange}
        >
            <div
                id={id}
                className={classNames("RenamePopup", className)}
            >
                <Input
                    id={`${id}-name`}
                    ref={inputRef}
                    value={name}
                    aria-label={translate("trackName")}
                    onChange={event => setName(event.target.value)}
                    onPressEnter={onOk}
                />
                <p>{translate("renameEmpty")}</p>
            </div>
        </Modal>
    );
};

export { RenamePopup };
