import type { IconProp } from "@fortawesome/fontawesome-svg-core";
import {
    faBackwardStep,
    faForwardStep,
    faLayerGroup,
    faListOl,
    faMusic,
    faPause,
    faPlay,
    faShuffle,
    faVolumeHigh,
} from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import { Button, Rate, Tooltip } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useTauriEvent } from "../../hooks/UseTauriEvent";
import type { LocalizeFunction } from "../../localization/Localization";
import { formatTime, type PlayerState, sendCommand } from "../../utilities/app/Player";
import type { CommonProps } from "../Types";
import { LiveSlider } from "../wrappers/LiveSlider";

/**
 * The props for the {@link PlayerBar} component.
 */
type PlayerBarProps = {
    player: PlayerState;
    /** The name of the current track. */
    trackName: string | null;
    /** The files that are selected in the track list. They are changed when Ctrl is pressed. */
    selectedTrackIds: number[];
    /** A value indicating whether the track list shows only the queue. */
    queueShown: boolean;
    onToggleQueue: () => void;
    onShowCurrent: () => void;
    onRate: (trackIds: number[], rating: number | null) => void;
    /** Called after a slider was used, so that the keys go to the track list again. */
    onDone: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * The playback buttons, the position, the volumes and the rating.
 * @param param0 The component props: {@link PlayerBarProps}.
 * @returns A component.
 */
let PlayerBar = ({
    className,
    id,
    player,
    trackName,
    selectedTrackIds,
    queueShown,
    onToggleQueue,
    onShowCurrent,
    onRate,
    onDone,
    translate,
}: PlayerBarProps) => {
    const { current } = player;
    const position = usePosition();
    const ctrl = React.useRef(false);
    const usesPointer = React.useRef(false);
    const canChangeTrack = current !== null || selectedTrackIds.length > 0;

    const rememberInput = React.useCallback((event: React.PointerEvent | React.KeyboardEvent) => {
        ctrl.current = event.ctrlKey || event.metaKey;
        usesPointer.current = event.type === "pointerdown";
    }, []);

    /** With the keyboard, the control keeps the focus so that it can be used again. */
    const finish = React.useCallback(() => {
        if (usesPointer.current) {
            // The slider takes the focus after this.
            setTimeout(onDone);
        }
    }, [onDone]);

    /** The files that the track volume and the rating change. */
    const getTargets = React.useCallback(() => {
        if (ctrl.current) {
            return selectedTrackIds;
        }
        return current ? [current.track_id] : [];
    }, [current, selectedTrackIds]);

    const onSeek = React.useCallback(
        (value: number) => {
            sendCommand({ type: "seek", value });
            finish();
        },
        [finish]
    );

    const setVolume = React.useCallback((value: number) => {
        sendCommand({ type: "set_volume", value: value / 100 });
    }, []);

    const onVolume = React.useCallback(
        (value: number) => {
            setVolume(value);
            finish();
        },
        [finish, setVolume]
    );

    const setTrackVolume = React.useCallback(
        (value: number) => {
            const targets = getTargets();
            if (targets.length > 0) {
                sendCommand({ type: "set_track_volume", value: [targets, value / 100] });
            }
        },
        [getTargets]
    );

    // Saving the volume of a large selection takes time, so it is saved only once.
    const onLiveTrackVolume = React.useCallback(
        (value: number) => {
            if (!ctrl.current) {
                setTrackVolume(value);
            }
        },
        [setTrackVolume]
    );

    const onTrackVolume = React.useCallback(
        (value: number) => {
            setTrackVolume(value);
            finish();
        },
        [finish, setTrackVolume]
    );

    const onRating = React.useCallback(
        (stars: number) => {
            const targets = getTargets();
            if (targets.length > 0) {
                // Clicking the same star again gives 0, which removes the rating.
                onRate(targets, stars === 0 ? null : stars * 200);
            }
            finish();
        },
        [getTargets, finish, onRate]
    );

    const buttons = [
        {
            key: "previous",
            title: translate("previousTrack"),
            icon: faBackwardStep,
            disabled: !player.can_go_back,
            onClick: () => sendCommand({ type: "previous" }),
        },
        {
            key: "play",
            title: translate(player.playing ? "pause" : "play"),
            icon: player.playing ? faPause : faPlay,
            onClick: () => sendCommand({ type: player.playing ? "pause" : "resume" }),
        },
        {
            key: "next",
            title: translate("nextTrack"),
            icon: faForwardStep,
            onClick: () => sendCommand({ type: "next" }),
        },
        { key: "queue", title: translate("showQueue"), icon: faListOl, active: queueShown, onClick: onToggleQueue },
        {
            key: "shuffle",
            title: translate("shuffle"),
            icon: faShuffle,
            active: player.shuffle,
            onClick: () => sendCommand({ type: "set_shuffle", value: !player.shuffle }),
        },
        {
            key: "stack",
            title: translate("stackQueue"),
            icon: faLayerGroup,
            active: player.stack_mode,
            onClick: () => sendCommand({ type: "set_stack_mode", value: !player.stack_mode }),
        },
    ];

    return (
        <div
            id={id}
            className={classNames("PlayerBar", className)}
            onPointerDownCapture={rememberInput}
            onKeyDownCapture={rememberInput}
        >
            <div className="PlayerBar-row">
                {buttons.map(button => (
                    <Tooltip
                        key={button.key}
                        title={button.title}
                    >
                        <Button
                            id={`${id}-${button.key}`}
                            type={button.active ? "primary" : "default"}
                            aria-label={button.title}
                            aria-pressed={button.active}
                            disabled={button.disabled}
                            icon={<FontAwesomeIcon icon={button.icon as IconProp} />}
                            onMouseDown={keepFocus}
                            onClick={button.onClick}
                        />
                    </Tooltip>
                ))}
                <button
                    id={`${id}-title`}
                    type="button"
                    className="PlayerBar-title"
                    title={trackName ?? undefined}
                    aria-label={trackName ? `${trackName}. ${translate("showPlayingTrack")}` : undefined}
                    disabled={current === null}
                    onMouseDown={keepFocus}
                    onClick={onShowCurrent}
                >
                    {trackName ?? translate("nothingPlaying")}
                </button>
                <span
                    id={`${id}-time`}
                    className="PlayerBar-time"
                >
                    {current?.duration ? `-${formatTime(current.duration - position)}` : formatTime(position)}
                </span>
            </div>
            <LiveSlider
                id={`${id}-position`}
                label={translate("position")}
                max={current?.duration ?? 1}
                value={current?.duration ? position : 0}
                disabled={!current?.duration}
                format={formatTime}
                onComplete={onSeek}
            />
            <div className="PlayerBar-row">
                <Tooltip title={translate("volume")}>
                    <FontAwesomeIcon icon={faVolumeHigh as IconProp} />
                </Tooltip>
                <LiveSlider
                    id={`${id}-volume`}
                    className="PlayerBar-volume"
                    label={translate("volume")}
                    max={100}
                    value={Math.round(player.volume * 100)}
                    format={formatPercent}
                    onLive={setVolume}
                    onComplete={onVolume}
                />
                <Tooltip title={translate("selectedWithCtrl", undefined, { name: translate("trackVolume") })}>
                    <FontAwesomeIcon icon={faMusic as IconProp} />
                </Tooltip>
                <LiveSlider
                    id={`${id}-track-volume`}
                    className="PlayerBar-volume"
                    label={translate("trackVolume")}
                    max={200}
                    value={Math.round((current?.volume ?? 1) * 100)}
                    disabled={!canChangeTrack}
                    format={formatPercent}
                    onLive={onLiveTrackVolume}
                    onComplete={onTrackVolume}
                />
                <Tooltip title={translate("selectedWithCtrl", undefined, { name: translate("rating") })}>
                    <span>
                        <Rate
                            id={`${id}-rating`}
                            allowHalf
                            disabled={!canChangeTrack}
                            value={(current?.rating ?? 0) / 200}
                            onChange={onRating}
                        />
                    </span>
                </Tooltip>
            </div>
        </div>
    );
};

PlayerBar = styled(PlayerBar)`
    display: flex;
    flex-direction: column;
    .PlayerBar-row {
        display: flex;
        align-items: center;
        gap: 8px;
    }
    .PlayerBar-title {
        flex: 1;
        min-width: 0;
        padding: 0 8px;
        border: none;
        background: none;
        color: inherit;
        font: inherit;
        font-weight: 600;
        text-align: left;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        cursor: pointer;
    }
    .PlayerBar-title:disabled {
        cursor: default;
        font-weight: 400;
        opacity: 0.6;
    }
    .PlayerBar-time {
        font-variant-numeric: tabular-nums;
    }
    .PlayerBar-volume {
        flex: 1;
        min-width: 60px;
    }
`;

/** The playback position in seconds. It changes often, so only this component uses it. */
const usePosition = () => {
    const [position, setPosition] = React.useState(0);
    useTauriEvent<number>("player-position", setPosition);
    return position;
};

/** Clicking a button doesn't take the focus from the track list. */
const keepFocus = (event: React.MouseEvent) => event.preventDefault();

const formatPercent = (value: number) => `${value} %`;

export { PlayerBar };
