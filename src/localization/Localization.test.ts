import { expect, it } from "vitest";
import messagesEnglish from "./en/messages.json";
import settingsEnglish from "./en/settings.json";
import uiEnglish from "./en/ui.json";
import messagesFinnish from "./fi/messages.json";
import settingsFinnish from "./fi/settings.json";
import uiFinnish from "./fi/ui.json";

const english: Record<string, string> = { ...uiEnglish, ...messagesEnglish, ...settingsEnglish };
const finnish: Record<string, string> = { ...uiFinnish, ...messagesFinnish, ...settingsFinnish };

it("has every text once in both languages", () => {
    const files = [uiEnglish, messagesEnglish, settingsEnglish];
    expect(Object.keys(english)).toHaveLength(files.reduce((count, file) => count + Object.keys(file).length, 0));
    expect(Object.keys(finnish).sort()).toEqual(Object.keys(english).sort());
    expect(Object.entries(finnish).filter(([, text]) => text.trim() === "")).toEqual([]);
});

it("has the same values in both languages", () => {
    const getValues = (text: string) => [...text.matchAll(/\{+[\w:]+\}+/g)].map(match => match[0]).sort();
    for (const [key, text] of Object.entries(english)) {
        expect(getValues(finnish[key]), key).toEqual(getValues(text));
    }
});

it("has no unused texts", () => {
    const files = import.meta.glob<string>("/src/**/*.{ts,tsx}", { eager: true, query: "?raw", import: "default" });
    const sources = Object.entries(files)
        .filter(([file]) => !file.includes(".test."))
        .map(([, text]) => text)
        .join("\n");
    // The names are also used without calling the function directly, such as in lists.
    expect(Object.keys(english).filter(key => !sources.includes(`"${key}"`))).toEqual([]);
});
