import { describe, expect, it } from "vitest";
import { getKeyAction, type KeyContext, type KeyPress } from "./Keyboard";

const press = (key: string, options: Partial<KeyPress> = {}, context: KeyContext = "list") =>
    getKeyAction(
        { key, code: "", ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...options },
        context
    );
const ctrl = { ctrlKey: true };

describe("in the track list", () => {
    it("has the shortcuts of the old version", () => {
        expect(press("F2")).toEqual({ type: "rename" });
        expect(press("F1")).toEqual({ type: "help" });
        expect(press("F3")).toEqual({ type: "savedQueues" });
        expect(press("F4")).toEqual({ type: "trackInfo" });
        expect(press("s", ctrl)).toEqual({ type: "saveQueue" });
        expect(press("F6")).toEqual({ type: "toggleQueueView" });
        expect(press("F7")).toEqual({ type: "scrambleQueue" });
        expect(press("F8")).toEqual({ type: "toggleAlternateQueueView" });
        expect(press("F9")).toEqual({ type: "showAll" });
        expect(press("Enter")).toEqual({ type: "play" });
        expect(press("Delete")).toEqual({ type: "remove" });
        expect(press("Escape")).toEqual({ type: "clearSearch" });
        expect(press("ArrowLeft")).toEqual({ type: "seek", seconds: -5 });
        expect(press("ArrowRight")).toEqual({ type: "seek", seconds: 5 });
        expect(press("a", ctrl)).toEqual({ type: "selectAll" });
        expect(press("d", ctrl)).toEqual({ type: "clearQueue" });
        expect(press("f", ctrl)).toEqual({ type: "focusSearch" });
        expect(press("p", ctrl)).toEqual({ type: "popStash" });
        expect(press("q", { metaKey: true })).toEqual({ type: "quit" });
        expect(press("T", ctrl)).toEqual({ type: "stashQueue" });
    });

    it("changes the queues", () => {
        expect(press("+")).toEqual({ type: "toggleQueue", queue: "main" });
        // Many keyboards need Shift for these.
        expect(press("*", { shiftKey: true })).toEqual({ type: "toggleQueue", queue: "alternate" });
        expect(press("+", ctrl)).toEqual({ type: "putFirst", queue: "main" });
        expect(press("*", { ...ctrl, shiftKey: true })).toEqual({ type: "putFirst", queue: "alternate" });
        expect(press("PageUp", ctrl)).toEqual({ type: "moveInQueue", queue: "main", to: "start" });
        expect(press("PageDown", { ...ctrl, shiftKey: true })).toEqual({
            type: "moveInQueue",
            queue: "alternate",
            to: "end",
        });
    });

    it("changes the track", () => {
        expect(press("ArrowLeft", ctrl)).toEqual({ type: "previousTrack" });
        expect(press("ArrowRight", { metaKey: true })).toEqual({ type: "nextTrack" });
        expect(press("ArrowRight", ctrl, "button")).toEqual({ type: "nextTrack" });
        expect(press("ArrowRight", { ...ctrl, shiftKey: true })).toBeNull();
        for (const context of ["search", "slider", "input"] as const) {
            expect(press("ArrowRight", ctrl, context)).toBeNull();
        }
    });

    it("starts a search from characters", () => {
        expect(press("ä")).toEqual({ type: "startSearch", text: "ä" });
        // AltGr+2 on a Finnish keyboard.
        expect(press("@", { ctrlKey: true, altKey: true })).toEqual({ type: "startSearch", text: "@" });
        expect(press("Shift", { shiftKey: true })).toBeNull();
        expect(press("Dead")).toBeNull();
    });

    it("moves and selects", () => {
        expect(press("ArrowDown")).toEqual({ type: "move", by: "row", direction: 1, extend: false });
        expect(press("PageUp", { shiftKey: true })).toEqual({ type: "move", by: "page", direction: -1, extend: true });
        expect(press("End")).toEqual({ type: "move", by: "all", direction: 1, extend: false });
    });
});

it("prevents what the browser would do", () => {
    for (const key of ["F3", "F5", "F7"]) {
        expect(press(key, {}, "input")).toEqual({ type: "block" });
    }
    for (const key of ["r", "s", "p", "g", "u"]) {
        expect(press(key, ctrl, "input")).toEqual({ type: "block" });
    }
    expect(press("r", { ...ctrl, shiftKey: true })).toEqual({ type: "block" });
    expect(press("F4", { altKey: true })).toBeNull();
});

it("leaves writing to the search box", () => {
    for (const key of ["a", " ", "+", "*", "ArrowLeft", "Home", "Delete", "Backspace"]) {
        expect(press(key, {}, "search")).toBeNull();
    }
    for (const key of ["a", "c", "v", "x", "z"]) {
        expect(press(key, ctrl, "search")).toBeNull();
    }
    expect(press("+", { code: "NumpadAdd" }, "search")).toEqual({ type: "toggleQueue", queue: "main" });
    expect(press("ArrowDown", {}, "search")).toEqual({ type: "focusList" });
    expect(press("Enter", {}, "search")).toEqual({ type: "focusList" });
    expect(press("Escape", {}, "search")).toEqual({ type: "clearSearch" });
    expect(press("F6", {}, "search")).toEqual({ type: "toggleQueueView" });
});

it("leaves the keys of the other controls to them", () => {
    expect(press("ArrowLeft", {}, "slider")).toBeNull();
    expect(press("+", {}, "slider")).toEqual({ type: "toggleQueue", queue: "main" });
    expect(press("Enter", {}, "button")).toBeNull();
    expect(press("ArrowDown", {}, "button")).toEqual({ type: "move", by: "row", direction: 1, extend: false });
    expect(press("Escape", {}, "input")).toBeNull();
});
