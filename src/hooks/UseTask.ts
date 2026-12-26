import { Channel } from "@tauri-apps/api/core";
import * as React from "react";
import type { ProgressChannel, TaskProgress } from "../utilities/app/Library";

/** The state of a slow task of the backend. */
type Task = {
    running: boolean;
    /** `null` before the first report. */
    progress: TaskProgress | null;
    error: string | null;
    /** Runs the task. The result is `undefined` if it failed, and then `error` has the reason. */
    run: <T>(task: (channel: ProgressChannel) => Promise<T>) => Promise<T | undefined>;
};

/**
 * Runs slow tasks and follows their progress.
 * @returns The state of the task and the function to run it.
 */
const useTask = (): Task => {
    const [running, setRunning] = React.useState(false);
    const [progress, setProgress] = React.useState<TaskProgress | null>(null);
    const [error, setError] = React.useState<string | null>(null);

    const run: Task["run"] = React.useCallback(async task => {
        setRunning(true);
        setProgress(null);
        setError(null);
        const channel: ProgressChannel = new Channel<TaskProgress>();
        channel.onmessage = setProgress;
        try {
            return await task(channel);
        } catch (e) {
            setError(String(e));
            return undefined;
        } finally {
            setRunning(false);
        }
    }, []);

    return { running, progress, error, run };
};

export type { Task };
export { useTask };
