import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { LocalizeFunction } from "../../localization/Localization";
import type { PlayerState } from "../../utilities/app/Player";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link StatusBar} component.
 */
type StatusBarProps = {
    player: PlayerState;
    /** The number of tracks in the track list. */
    shown: number;
    /** The number of tracks in the album. */
    total: number;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * The numbers of the tracks, and the output device.
 * @param param0 The component props: {@link StatusBarProps}.
 * @returns A component.
 */
let StatusBar = ({ className, id, player, shown, total, translate }: StatusBarProps) => (
    <div
        id={id}
        className={classNames("StatusBar", className)}
    >
        <span>{translate("queuedCount", undefined, { count: player.queue.length })}</span>
        {player.stash.length > 0 && <span>{translate("stashedCount", undefined, { count: player.stash.length })}</span>}
        <span>{translate("shownCount", undefined, { count: shown })}</span>
        <span>{translate("totalCount", undefined, { count: total })}</span>
        {player.quiet && <span>{translate("quietHours")}</span>}
        <span className="StatusBar-device">{player.device}</span>
    </div>
);

StatusBar = styled(StatusBar)`
    display: flex;
    gap: 16px;
    font-size: 12px;
    white-space: nowrap;
    opacity: 0.75;
    .StatusBar-device {
        flex: 1;
        overflow: hidden;
        text-overflow: ellipsis;
        text-align: right;
    }
`;

export { StatusBar };
