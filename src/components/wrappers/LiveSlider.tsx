import { Slider } from "antd";
import classNames from "classnames";
import * as React from "react";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link LiveSlider} component.
 */
type LiveSliderProps = {
    value: number;
    max: number;
    label: string;
    disabled?: boolean;
    /** Formats the value in the tooltip. */
    format: (value: number) => string;
    /** Called while the slider is dragged, but not for every small movement. */
    onLive?: (value: number) => void;
    /** Called with the final value. */
    onComplete: (value: number) => void;
} & CommonProps;

/**
 * A slider for a value of the backend. It shows the user's value until the backend has had time to answer.
 * @param param0 The component props: {@link LiveSliderProps}.
 * @returns A component.
 */
const LiveSlider = ({ className, id, value, max, label, disabled, format, onLive, onComplete }: LiveSliderProps) => {
    const [ownValue, setOwnValue] = React.useState<number | null>(null);
    const timer = React.useRef<ReturnType<typeof setTimeout>>(undefined);
    const lastLive = React.useRef(0);

    React.useEffect(() => () => clearTimeout(timer.current), []);

    const onChange = React.useCallback(
        (changed: number) => {
            clearTimeout(timer.current);
            setOwnValue(changed);
            const now = performance.now();
            if (now - lastLive.current > LIVE_INTERVAL) {
                lastLive.current = now;
                onLive?.(changed);
            }
        },
        [onLive]
    );

    const onChangeComplete = React.useCallback(
        (changed: number) => {
            onComplete(changed);
            clearTimeout(timer.current);
            timer.current = setTimeout(() => setOwnValue(null), ANSWER_TIME);
        },
        [onComplete]
    );

    return (
        <Slider
            id={id}
            className={classNames("LiveSlider", className)}
            min={0}
            max={max}
            disabled={disabled}
            value={ownValue ?? value}
            ariaLabelForHandle={label}
            tooltip={{ formatter: shown => format(shown ?? 0) }}
            onChange={onChange}
            onChangeComplete={onChangeComplete}
        />
    );
};

/** Milliseconds between the live values. */
const LIVE_INTERVAL = 100;
/** The position of the player is sent every 250 milliseconds. */
const ANSWER_TIME = 400;

export { LiveSlider };
