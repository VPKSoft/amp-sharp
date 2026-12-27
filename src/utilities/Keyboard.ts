/** The part of the window that has the focus. */
export type KeyContext =
    /** The track list, or nothing in particular. */
    | "list"
    | "search"
    | "slider"
    | "button"
    /** Another control that needs its keys itself. */
    | "input";

/** The used properties of a `KeyboardEvent`. */
export type KeyPress = Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "shiftKey" | "altKey" | "metaKey">;

export type QueueKind = "main" | "alternate";

export type KeyAction =
    /** Moves in the track list. `extend` selects the tracks on the way. */
    | { type: "move"; by: "row" | "page" | "all"; direction: 1 | -1; extend: boolean }
    /** Adds the selected tracks to the end of the queue or removes them from it. */
    | { type: "toggleQueue"; queue: QueueKind }
    | { type: "putFirst"; queue: QueueKind }
    | { type: "moveInQueue"; queue: QueueKind; to: "start" | "end" }
    | { type: "seek"; seconds: number }
    /** Starts a new search with the character. */
    | { type: "startSearch"; text: string }
    | {
          type:
              | "clearQueue"
              | "clearSearch"
              | "focusList"
              | "focusSearch"
              | "help"
              | "nextTrack"
              | "play"
              | "popStash"
              | "previousTrack"
              | "quit"
              | "remove"
              | "rename"
              | "savedQueues"
              | "saveQueue"
              | "scrambleQueue"
              | "selectAll"
              | "showAll"
              | "stashQueue"
              | "toggleAlternateQueueView"
              | "togglePause"
              | "toggleQueueView"
              | "trackInfo"
              /** Does nothing. It only prevents what the browser would do, such as reloading or printing. */
              | "block";
      };

const functionKeys: Partial<Record<string, KeyAction>> = {
    F1: { type: "help" },
    F2: { type: "rename" },
    F3: { type: "savedQueues" },
    F4: { type: "trackInfo" },
    F6: { type: "toggleQueueView" },
    F7: { type: "scrambleQueue" },
    F8: { type: "toggleAlternateQueueView" },
    F9: { type: "showAll" },
};

const commandKeys: Partial<Record<string, KeyAction>> = {
    a: { type: "selectAll" },
    d: { type: "clearQueue" },
    f: { type: "focusSearch" },
    p: { type: "popStash" },
    q: { type: "quit" },
    s: { type: "saveQueue" },
    t: { type: "stashQueue" },
};

const editingKeys = ["a", "c", "v", "x", "y", "z"];
const sliderKeys = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End"];
const listKeys = ["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Enter"];

/**
 * Decides what a key does.
 * @param press The pressed key.
 * @param context The part of the window that has the focus.
 * @returns The action, or `null` if the key is left to the focused control.
 */
export const getKeyAction = (press: KeyPress, context: KeyContext): KeyAction | null => {
    const { key, code, shiftKey: extend } = press;
    // AltGr writes characters such as @, and Windows reports it as Ctrl+Alt.
    const command = press.metaKey || (press.ctrlKey && !press.altKey);
    const altGr = press.ctrlKey && press.altKey;
    if (press.altKey && !altGr) {
        return null;
    }

    const isFunctionKey = /^F\d+$/.test(key);
    // In a text these move by a word, and in a slider they move it.
    const isArrow = key === "ArrowLeft" || key === "ArrowRight";
    if (command && isArrow && (context === "search" || context === "slider")) {
        return null;
    }
    if (command || isFunctionKey) {
        const letter = key.toLowerCase();
        const isDevelopment = key === "F12" || (command && extend && letter === "i");
        const isEditing = command && editingKeys.includes(letter) && (letter !== "a" || context !== "list");
        if (isDevelopment || isEditing) {
            return null;
        }
        // The other controls only lose the shortcuts of the browser.
        const isBrowserKey = isFunctionKey || key.length === 1;
        if (context === "input") {
            return isBrowserKey ? { type: "block" } : null;
        }
        const action = isFunctionKey ? functionKeys[key] : getCommandAction(key, letter, extend);
        return action ?? (isBrowserKey ? { type: "block" } : null);
    }

    if (context === "input") {
        return null;
    }
    if (key === "Escape") {
        return { type: "clearSearch" };
    }

    if (context === "search") {
        if (listKeys.includes(key)) {
            return { type: "focusList" };
        }
        // The characters + and * can be searched with the other keys.
        return code === "NumpadAdd" || code === "NumpadMultiply" ? getQueueToggle(key) : null;
    }

    if (context === "slider" && sliderKeys.includes(key)) {
        return null;
    }
    if (context === "button" && (key === "Enter" || key === " ")) {
        return null;
    }

    switch (key) {
        case "ArrowUp":
        case "ArrowDown":
            return { type: "move", by: "row", direction: key === "ArrowUp" ? -1 : 1, extend };
        case "PageUp":
        case "PageDown":
            return { type: "move", by: "page", direction: key === "PageUp" ? -1 : 1, extend };
        case "Home":
        case "End":
            return { type: "move", by: "all", direction: key === "Home" ? -1 : 1, extend };
        case "ArrowLeft":
        case "ArrowRight":
            return { type: "seek", seconds: key === "ArrowLeft" ? -5 : 5 };
        case "Enter":
            return { type: "play" };
        case "Delete":
            return { type: "remove" };
        case " ":
            return { type: "togglePause" };
        case "+":
        case "*":
            return getQueueToggle(key);
        default:
            return key.length === 1 ? { type: "startSearch", text: key } : null;
    }
};

const getQueueToggle = (key: string): KeyAction => ({
    type: "toggleQueue",
    queue: key === "*" ? "alternate" : "main",
});

const getCommandAction = (key: string, letter: string, shift: boolean): KeyAction | undefined => {
    switch (key) {
        case "ArrowLeft":
        case "ArrowRight":
            return shift ? undefined : { type: key === "ArrowLeft" ? "previousTrack" : "nextTrack" };
        case "+":
            return { type: "putFirst", queue: "main" };
        case "*":
            return { type: "putFirst", queue: "alternate" };
        case "PageUp":
        case "PageDown":
            return {
                type: "moveInQueue",
                queue: shift ? "alternate" : "main",
                to: key === "PageUp" ? "start" : "end",
            };
        default:
            return shift ? undefined : commandKeys[letter];
    }
};
