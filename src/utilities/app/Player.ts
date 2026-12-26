import { invoke } from "@tauri-apps/api/core";
import type { QueueKind } from "../Keyboard";

/** The track that is playing or paused. */
type CurrentTrack = {
    album_track_id: number;
    track_id: number;
    path: string;
    /** In seconds, if it is known. */
    duration: number | null;
    /** 1 is the original volume. */
    volume: number;
    /** From 0 to 1000, or `null` if the user hasn't rated the track. */
    rating: number | null;
};

/** The state of the player in the backend (`State` in `player.rs`). */
type PlayerState = {
    album_id: number | null;
    current: CurrentTrack | null;
    playing: boolean;
    /** From 0 to 1. */
    volume: number;
    shuffle: boolean;
    stack_mode: boolean;
    /** It is a quiet hour now. */
    quiet: boolean;
    can_go_back: boolean;
    /** The ids of the album tracks in playing order. */
    queue: number[];
    alternate_queue: number[];
    stash: number[];
    /** The name of the output device. */
    device: string | null;
};

/** Something the user should know about. */
type PlayerNotice =
    | { type: "track_failed"; value: { path: string; error: string } }
    | { type: "too_many_failures"; value: number }
    | { type: "seek_failed" | "output_lost" | "library_error"; value: string }
    | { type: "nothing_to_play" | "quit" };

/** Where the tracks of a saved queue go. */
type QueuePlacement = "replace" | "start" | "end";

type QueueEdit = "toggle" | "put_first" | "move_to_start" | "move_to_end" | "scramble" | "clear";

/** The commands of the player that are used here (`Command` in `player.rs`). */
type PlayerCommand =
    | { type: "resume" | "pause" | "toggle_pause" | "next" | "previous" | "stash_queue" | "pop_stash" }
    | { type: "select_album" | "play" | "seek" | "seek_by" | "set_volume"; value: number }
    | { type: "set_shuffle" | "set_stack_mode"; value: boolean }
    | { type: "edit_queue"; value: [QueueKind, QueueEdit, number[]] }
    | { type: "queue_saved"; value: [number, QueuePlacement] }
    | { type: "set_rating"; value: [number[], number | null] }
    | { type: "set_track_volume"; value: [number[], number] };

/** Sends a command to the player. Its result comes as a new state. */
const sendCommand = (command: PlayerCommand) => {
    // If the player isn't running, reading its state has already reported the reason.
    invoke("player_command", { command }).catch(() => undefined);
};

/** What went wrong with the command line options. */
const getStartupProblems = () => invoke<string[]>("startup_problems");

const getPlayerState = () => invoke<PlayerState>("player_state");

/** Formats seconds as `m:ss`. */
const formatTime = (seconds: number) => {
    const whole = Math.max(0, Math.floor(seconds));
    return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
};

const getFileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

export type { CurrentTrack, PlayerCommand, PlayerNotice, PlayerState, QueuePlacement };
export { formatTime, getFileName, getPlayerState, getStartupProblems, sendCommand };
