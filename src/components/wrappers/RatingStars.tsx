import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link RatingStars} component.
 */
type RatingStarsProps = {
    /** From 0 to 1000, or `null` if the user hasn't rated the track. */
    rating: number | null;
} & CommonProps;

/**
 * Shows a rating as five stars. This is lighter than the antd component, because the track list has many of these.
 * @param param0 The component props: {@link RatingStarsProps}.
 * @returns A component.
 */
let RatingStars = ({ className, id, rating }: RatingStarsProps) => (
    <span
        id={id}
        className={classNames("RatingStars", className)}
        role="img"
        aria-label={rating === null ? "-" : `${rating / 200} / 5`}
    >
        ★★★★★
        {rating !== null && (
            <span
                className="RatingStars-value"
                style={{ width: `${rating / 10}%` }}
            >
                ★★★★★
            </span>
        )}
    </span>
);

RatingStars = styled(RatingStars)`
    position: relative;
    display: inline-block;
    letter-spacing: 1px;
    white-space: nowrap;
    color: rgba(128, 128, 128, 0.3);
    .RatingStars-value {
        position: absolute;
        left: 0;
        top: 0;
        overflow: hidden;
        color: #fadb14;
    }
`;

export { RatingStars };
