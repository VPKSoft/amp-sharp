import { open } from "@tauri-apps/plugin-dialog";
import { Alert, Button, Image, Input, Modal, Tabs } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useTrackImage } from "../../hooks/UseTrackImage";
import type { LocalizeFunction } from "../../localization/Localization";
import {
    type FileTags,
    formatDate,
    getTrackDetails,
    setFileTags,
    setTrackImage,
    setTrackInfo,
    type TrackDetails,
    type TrackInfo,
} from "../../utilities/app/Library";
import { formatTime } from "../../utilities/app/Player";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link TrackInfoPopup} component.
 */
type TrackInfoPopupProps = {
    trackId: number;
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * Shows and changes the tags of a file, what the library knows about it, and its image. Render this only when it is
 * needed.
 * @param param0 The component props: {@link TrackInfoPopupProps}.
 * @returns A component.
 */
let TrackInfoPopup = ({ className, id, trackId, onClose, translate }: TrackInfoPopupProps) => {
    const imageUrl = useTrackImage(trackId);
    const [details, setDetails] = React.useState<TrackDetails | null>(null);
    const [tags, setTags] = React.useState<FileTags | null>(null);
    const [info, setInfo] = React.useState<TrackInfo | null>(null);
    const [tab, setTab] = React.useState<Tab>("file");
    const [saving, setSaving] = React.useState(false);
    const [error, setError] = React.useState<string | null>(null);

    const load = React.useCallback(async () => {
        const result = await getTrackDetails(trackId);
        setDetails(result);
        setTags(result.file?.tags ?? null);
        setInfo(result.info);
        return result;
    }, [trackId]);

    React.useEffect(() => {
        load().then(
            result => {
                if (result.file === null) {
                    setTab("library");
                }
            },
            e => setError(String(e))
        );
    }, [load]);

    const run = async (change: () => Promise<void>) => {
        setSaving(true);
        setError(null);
        try {
            await change();
        } catch (e) {
            setError(String(e));
        } finally {
            setSaving(false);
        }
    };

    const file = details?.file ?? null;
    const readOnly = file?.read_only ?? true;
    const tagsChanged = tags !== null && file !== null && isDifferent(tags, file.tags);
    const infoChanged = info !== null && details !== null && isDifferent(info, details.info);
    const canSave = tab === "file" ? tagsChanged && !readOnly : infoChanged;

    /** The changes of the other tab stay unsaved. */
    const onSave = () =>
        run(async () => {
            if (tab === "file" && tags !== null) {
                await setFileTags(trackId, tags);
                const result = await getTrackDetails(trackId);
                setDetails(result);
                setTags(result.file?.tags ?? null);
                if (!infoChanged) {
                    setInfo(result.info);
                }
            } else if (info !== null) {
                await setTrackInfo(trackId, info);
                const result = await getTrackDetails(trackId);
                setDetails(result);
                setInfo(result.info);
            }
        });

    const onChooseImage = async () => {
        const path = await open({
            filters: [{ name: translate("image"), extensions: ["jpg", "jpeg", "png", "webp", "gif", "bmp"] }],
        });
        if (path !== null) {
            await run(async () => {
                await setTrackImage(trackId, path);
                setDetails(value => value && { ...value, has_image: true });
            });
        }
    };

    const onRemoveImage = () =>
        run(async () => {
            await setTrackImage(trackId, null);
            setDetails(value => value && { ...value, has_image: false });
        });

    return (
        <Modal
            title={translate("trackInfoTitle")}
            open
            centered
            width={820}
            mask={{ closable: false }}
            onCancel={onClose}
            footer={[
                <Button
                    key="save"
                    id={`${id}-save`}
                    type="primary"
                    loading={saving}
                    disabled={!canSave}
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
            ]}
        >
            <div
                id={id}
                className={classNames("TrackInfoPopup", className)}
            >
                <div className="TrackInfoPopup-columns">
                    <Tabs
                        id={`${id}-tabs`}
                        className="TrackInfoPopup-tabs"
                        activeKey={tab}
                        onChange={key => setTab(key as Tab)}
                        items={[
                            {
                                key: "file",
                                label: translate("fileTab"),
                                disabled: details !== null && file === null,
                                children: tags && (
                                    <>
                                        {readOnly ? (
                                            <Alert
                                                id={`${id}-read-only`}
                                                type="info"
                                                title={translate("readOnlyFile")}
                                            />
                                        ) : (
                                            <p>{translate("fileTabInfo")}</p>
                                        )}
                                        <Fields
                                            id={`${id}-tag`}
                                            names={fileFields}
                                            values={tags}
                                            disabled={readOnly || saving}
                                            onChange={setTags}
                                            translate={translate}
                                        />
                                        {!readOnly && info && (
                                            <Button
                                                id={`${id}-from-library`}
                                                disabled={saving}
                                                onClick={() => setTags({ ...tags, ...info })}
                                            >
                                                {translate("copyFromLibrary")}
                                            </Button>
                                        )}
                                    </>
                                ),
                            },
                            {
                                key: "library",
                                label: translate("libraryTab"),
                                children: info && (
                                    <>
                                        <p>{translate("libraryTabInfo")}</p>
                                        <Fields
                                            id={`${id}-info`}
                                            names={libraryFields}
                                            values={info}
                                            disabled={saving}
                                            onChange={setInfo}
                                            translate={translate}
                                        />
                                        {file && (
                                            <Button
                                                id={`${id}-from-file`}
                                                disabled={saving}
                                                onClick={() => setInfo(getInfo(file.tags))}
                                            >
                                                {translate("copyFromFile")}
                                            </Button>
                                        )}
                                    </>
                                ),
                            },
                        ]}
                    />
                    <div className="TrackInfoPopup-image">
                        {imageUrl ? (
                            <Image
                                id={`${id}-image`}
                                src={imageUrl}
                                alt={translate("coverImage")}
                                width={200}
                                preview={false}
                            />
                        ) : (
                            <p>{translate("noImage")}</p>
                        )}
                        <Button
                            id={`${id}-choose-image`}
                            disabled={saving}
                            onClick={() => void onChooseImage()}
                        >
                            {translate("chooseImage")}
                        </Button>
                        {details?.has_image && (
                            <Button
                                id={`${id}-remove-image`}
                                disabled={saving}
                                onClick={() => void onRemoveImage()}
                            >
                                {translate("removeImage")}
                            </Button>
                        )}
                    </div>
                </div>
                {error !== null && (
                    <Alert
                        id={`${id}-error`}
                        type="error"
                        title={translate("operationFailed", undefined, { error }, false)}
                    />
                )}
                {details && (
                    <div className="TrackInfoPopup-facts">
                        <div>{details.path}</div>
                        {file ? <div>{describeAudio(file.audio, file.size)}</div> : <div>{details.file_error}</div>}
                        <div>
                            {translate("playedCounts", undefined, {
                                user: details.played_by_user,
                                random: details.played_by_randomize,
                                skipped: details.skipped_early,
                            })}
                            {" · "}
                            {translate("addedAt", undefined, { date: formatDate(details.created_at) }, false)}
                        </div>
                    </div>
                )}
            </div>
        </Modal>
    );
};

TrackInfoPopup = styled(TrackInfoPopup)`
    .TrackInfoPopup-columns {
        display: flex;
        gap: 16px;
    }
    .TrackInfoPopup-tabs {
        flex: 1;
        min-width: 0;
    }
    .TrackInfoPopup-tabs .ant-tabs-content {
        max-height: 50vh;
        overflow-y: auto;
        padding-right: 8px;
    }
    .TrackInfoPopup-image {
        display: flex;
        flex-direction: column;
        flex: none;
        align-items: center;
        gap: 8px;
        width: 200px;
    }
    .TrackInfoPopup-facts {
        margin-top: 12px;
        font-size: 12px;
        opacity: 0.8;
        overflow-wrap: anywhere;
        user-select: text;
    }
`;

type Tab = "file" | "library";

const libraryFields = ["title", "artist", "album", "track_number", "year", "lyrics"] as const;
const fileFields = [
    "title",
    "artist",
    "album",
    "track_number",
    "track_total",
    "year",
    "genre",
    "album_artist",
    "original_artist",
    "conductor",
    "comment",
    "copyright",
    "lyrics",
] as const;

const labels = {
    title: "title",
    artist: "artist",
    album: "album",
    track_number: "trackNumber",
    track_total: "trackTotal",
    year: "year",
    genre: "genre",
    album_artist: "albumArtist",
    original_artist: "originalArtist",
    conductor: "conductor",
    comment: "comment",
    copyright: "trackCopyright",
    lyrics: "lyrics",
} as const;

type FieldsProps<T> = {
    names: readonly (keyof T & keyof typeof labels)[];
    values: T;
    disabled: boolean;
    onChange: (values: T) => void;
    translate: LocalizeFunction;
} & CommonProps;

/** The text boxes of a tab. */
let Fields = <T extends TrackInfo>({ className, id, names, values, disabled, onChange, translate }: FieldsProps<T>) => (
    <div
        id={id}
        className={className}
    >
        {names.map(name => {
            const props = {
                id: `${id}-${name}`,
                value: String(values[name]),
                disabled,
                onChange: (event: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) =>
                    onChange({ ...values, [name]: event.target.value }),
            };
            return (
                <React.Fragment key={name}>
                    <label htmlFor={props.id}>{translate(labels[name])}</label>
                    {name === "lyrics" ? (
                        <Input.TextArea
                            {...props}
                            autoSize={{ minRows: 3, maxRows: 10 }}
                        />
                    ) : (
                        <Input {...props} />
                    )}
                </React.Fragment>
            );
        })}
    </div>
);

Fields = styled(Fields)`
    display: grid;
    grid-template-columns: max-content 1fr;
    align-items: center;
    gap: 6px 12px;
    margin: 8px 0;
` as typeof Fields;

const isDifferent = <T extends object>(a: T, b: T) => (Object.keys(b) as (keyof T)[]).some(key => a[key] !== b[key]);

/** What the library saves from the tags. */
const getInfo = (tags: FileTags): TrackInfo => ({
    title: tags.title,
    artist: tags.artist,
    album: tags.album,
    track_number: tags.track_number,
    // The file can have the whole date.
    year: tags.year.slice(0, 4),
    lyrics: tags.lyrics,
});

const describeAudio = (audio: NonNullable<TrackDetails["file"]>["audio"], size: number) =>
    [
        audio.format,
        formatTime(audio.duration),
        audio.bitrate && `${audio.bitrate} kbit/s`,
        audio.sample_rate && `${audio.sample_rate / 1000} kHz`,
        audio.channels && (audio.channels === 2 ? "stereo" : audio.channels === 1 ? "mono" : `${audio.channels} ch`),
        `${(size / 1_000_000).toFixed(1)} MB`,
    ]
        .filter(Boolean)
        .join(" · ");

export { labels, TrackInfoPopup };
