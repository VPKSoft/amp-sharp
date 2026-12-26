import type { IconProp } from "@fortawesome/fontawesome-svg-core";
import { faTrash } from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { Alert, Button, Input, Modal, Popconfirm } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { LocalizeFunction } from "../../localization/Localization";
import { type Album, createAlbum, deleteAlbum, renameAlbum } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link AlbumsPopup} component.
 */
type AlbumsPopupProps = {
    albums: Album[];
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Adds, renames and deletes albums. The changes are saved at once. Render this only when it is needed.
 * @param param0 The component props: {@link AlbumsPopupProps}.
 * @returns A component.
 */
let AlbumsPopup = ({ className, id, albums, onClose, translate }: AlbumsPopupProps) => {
    const [name, setName] = React.useState("");
    const [error, setError] = React.useState<string | null>(null);

    const run = React.useCallback(async (change: () => Promise<unknown>) => {
        setError(null);
        try {
            await change();
            return true;
        } catch (e) {
            setError(String(e));
            return false;
        }
    }, []);

    const onAdd = async () => {
        if (name.trim() !== "" && (await run(() => createAlbum(name)))) {
            setName("");
        }
    };

    return (
        <Modal
            title={translate("albumsTitle")}
            open
            centered
            onCancel={onClose}
            footer={
                <Button
                    id={`${id}-close`}
                    type="primary"
                    onClick={onClose}
                >
                    {translate("close")}
                </Button>
            }
        >
            <div
                id={id}
                className={classNames("AlbumsPopup", className)}
            >
                <div className="AlbumsPopup-list">
                    {albums.map(album => (
                        <div
                            key={album.id}
                            className="AlbumsPopup-row"
                        >
                            <Input
                                // A new name from the library replaces the text.
                                key={album.name}
                                id={`${id}-name-${album.id}`}
                                defaultValue={album.name}
                                aria-label={translate("albumName")}
                                onPressEnter={event => event.currentTarget.blur()}
                                onBlur={event => {
                                    const input = event.currentTarget;
                                    const text = input.value.trim();
                                    if (text !== "" && text !== album.name) {
                                        void run(() => renameAlbum(album.id, text));
                                    }
                                }}
                            />
                            <span className="AlbumsPopup-count">
                                {translate("albumTracks", undefined, { count: album.track_count })}
                            </span>
                            <Popconfirm
                                title={translate("deleteAlbum", undefined, { name: album.name }, false)}
                                description={<div style={{ maxWidth: 320 }}>{translate("deleteAlbumInfo")}</div>}
                                okText={translate("delete")}
                                okButtonProps={{ danger: true, id: `${id}-confirm-${album.id}` }}
                                cancelText={translate("cancel")}
                                onConfirm={() => void run(() => deleteAlbum(album.id))}
                            >
                                <Button
                                    id={`${id}-delete-${album.id}`}
                                    aria-label={`${translate("delete")} ${album.name}`}
                                    // There must always be an album.
                                    disabled={albums.length < 2}
                                    icon={<FontAwesomeIcon icon={faTrash as IconProp} />}
                                />
                            </Popconfirm>
                        </div>
                    ))}
                </div>
                <div className="AlbumsPopup-row">
                    <Input
                        id={`${id}-new`}
                        placeholder={translate("newAlbum")}
                        aria-label={translate("newAlbum")}
                        value={name}
                        onChange={event => setName(event.target.value)}
                        onPressEnter={() => void onAdd()}
                    />
                    <Button
                        id={`${id}-add`}
                        disabled={name.trim() === ""}
                        onClick={() => void onAdd()}
                    >
                        {translate("add")}
                    </Button>
                </div>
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

AlbumsPopup = styled(AlbumsPopup)`
    display: flex;
    flex-direction: column;
    gap: 16px;
    .AlbumsPopup-list {
        display: flex;
        flex-direction: column;
        gap: 8px;
        max-height: 50vh;
        overflow-y: auto;
    }
    .AlbumsPopup-row {
        display: flex;
        align-items: center;
        gap: 8px;
    }
    .AlbumsPopup-count {
        flex: none;
        min-width: 120px;
        text-align: right;
        font-variant-numeric: tabular-nums;
    }
`;

export { AlbumsPopup };
