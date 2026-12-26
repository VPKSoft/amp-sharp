import { Channel, invoke } from "@tauri-apps/api/core";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useAntdToken } from "../../context/AntdThemeContext";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link Visualizer} component.
 */
type VisualizerProps = CommonProps;

/**
 * Draws the spectrum and the levels of the current track, the left channel on the left side. The frames go from the
 * backend directly to the canvas without React state.
 * @param param0 The component props: {@link VisualizerProps}.
 * @returns A component.
 */
let Visualizer = ({ className, id }: VisualizerProps) => {
    const canvasRef = React.useRef<HTMLCanvasElement | null>(null);
    const { token } = useAntdToken();
    const colors = React.useRef<[string, string]>(["", ""]);

    React.useEffect(() => {
        colors.current = [token.colorPrimary, token.colorPrimaryBorder];
    }, [token]);

    React.useEffect(() => {
        const canvas = canvasRef.current;
        const context = canvas?.getContext("2d");
        if (!canvas || !context) {
            return;
        }

        let newest: ArrayBuffer | null = null;
        let request = 0;
        const draw = () => {
            request = 0;
            if (newest !== null) {
                drawFrame(context, canvas, new Uint8Array(newest), colors.current);
            }
        };
        const channel = new Channel<ArrayBuffer>();
        channel.onmessage = frame => {
            newest = frame;
            if (request === 0) {
                request = requestAnimationFrame(draw);
            }
        };

        const resize = new ResizeObserver(() => {
            canvas.width = Math.round(canvas.clientWidth * devicePixelRatio);
            canvas.height = Math.round(canvas.clientHeight * devicePixelRatio);
        });
        resize.observe(canvas);

        // A minimized window needs no frames. If the player isn't running, there is nothing to show either.
        const updateWatching = () => {
            watch(document.hidden ? null : channel);
        };
        document.addEventListener("visibilitychange", updateWatching);
        updateWatching();

        return () => {
            cancelAnimationFrame(request);
            resize.disconnect();
            document.removeEventListener("visibilitychange", updateWatching);
            watch(null);
        };
    }, []);

    return (
        <canvas
            id={id}
            ref={canvasRef}
            className={classNames("Visualizer", className)}
            aria-hidden
        />
    );
};

Visualizer = styled(Visualizer)`
    display: block;
    width: 100%;
    height: 72px;
    flex: none;
`;

/** The number of the bars of a channel. A frame has the levels of both channels and then their bars. */
const BANDS = 64;

let watching: Promise<unknown> = Promise.resolve();

/** Starts or stops the frames. The calls wait for each other, because the backend could run them in another order. */
const watch = (channel: Channel<ArrayBuffer> | null) => {
    watching = watching
        .then(() => (channel ? invoke("watch_spectrum", { channel }) : invoke("unwatch_spectrum")))
        .catch(() => undefined);
};

const drawFrame = (
    context: CanvasRenderingContext2D,
    canvas: HTMLCanvasElement,
    frame: Uint8Array,
    [bottomColor, topColor]: [string, string]
) => {
    const { width, height } = canvas;
    context.clearRect(0, 0, width, height);
    const gap = width * 0.02;
    const channelWidth = (width - gap) / 2;
    const levelHeight = Math.max(2, height * 0.05);
    const barsHeight = height - levelHeight * 2;
    const step = channelWidth / BANDS;
    const gradient = context.createLinearGradient(0, 0, 0, barsHeight);
    gradient.addColorStop(0, topColor);
    gradient.addColorStop(1, bottomColor);

    for (let channel = 0; channel < 2; channel++) {
        const left = channel * (channelWidth + gap);
        context.fillStyle = gradient;
        for (let band = 0; band < BANDS; band++) {
            const barHeight = (frame[2 + channel * BANDS + band] / 255) * barsHeight;
            context.fillRect(left + band * step, barsHeight - barHeight, step * 0.8, barHeight);
        }
        context.fillStyle = bottomColor;
        context.fillRect(left, height - levelHeight, (frame[channel] / 255) * channelWidth, levelHeight);
    }
};

export { Visualizer };
