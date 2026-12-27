/*
MIT License

Copyright (c) 2024 Petteri Kautonen

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/

import { invoke } from "@tauri-apps/api/core";
import i18next from "i18next";
import * as React from "react";
import type { Locales } from "../../localization/Localization";

/** What to do after the last track of the queue. */
export type QueueFinishAction = "continue" | "stop" | "pop_stash" | "quit";

/**
 * The settings of the player.
 */
export type PlaybackSettings = {
    /** Use the shares in the random selection. Otherwise all tracks are equally likely. */
    biased: boolean;
    /** Percentages for high-rated, finished, new, and low-rated or skipped tracks. Together 100. */
    shares: [number, number, number, number];
    /** The number of last played files that aren't selected, 100 to 500. */
    memory: number;
    /** How many percent of the queue gets a new order after each track in stack mode. */
    stack_random_percentage: number;
    /** A track is skipped if less than this many percent of it was played. */
    skipped_percentage: number;
    /** Stop after this many files in a row that can't be played. */
    retry_count: number;
    /** The second one is used if the first one is `pop_stash` and the stash is empty. */
    queue_finish_actions: [QueueFinishAction, QueueFinishAction];
    /** Pausing the playback or lowering the volume at certain times of the day. */
    quiet_hours: {
        enabled: boolean;
        /** In the form 23:00. */
        from: string;
        to: string;
        /** Pause the playback instead of lowering the volume. */
        pause: boolean;
        /** How many percent the volume is lowered. */
        volume_percentage: number;
    };
};

/** How the names of the tracks are formed. */
export type NameSettings = {
    /** For example `{artist} - {title}`. */
    template: string;
    /** Shorter names are replaced with the file name. */
    minimum_length: number;
    /** Names without letters are replaced with the file name. */
    require_letters: boolean;
};

/**
 * The software settings returned by the Tauri app.
 */
export type Settings = {
    /** The current application locale used by the i18next library. */
    locale: Locales;
    /** A value indicating whether the plugin-window-state should be used to remember the previous window state. */
    save_window_state: boolean;
    /** A value indicating whether to use dark mode with the application. */
    dark_mode: boolean;
    /** The settings of the player. */
    playback: PlaybackSettings;
    /** How the names of the tracks are formed. */
    names: NameSettings;
    /** A value indicating whether to show the visualizer. */
    show_visualizer: boolean;
    /** A value indicating whether to show the cover image of the playing track. */
    show_image: boolean;
    /** A value indicating whether to show the ratings in the track list. */
    show_rating: boolean;
    /** The columns of the track list from left to right. */
    columns: string[];
    /** A value indicating whether a load error occurred. */
    error: boolean;
    /** An error message if one occurred. */
    error_message: string;
};

/** The defaults of `NameSettings` in `track_name.rs`. */
export const defaultNames: NameSettings = {
    template: "{artist} - {album} - ({track:00}) {title}",
    minimum_length: 5,
    require_letters: true,
};

/**
 * The default settings. These match the `AppConfig::default` values of the Tauri backend.
 */
const defaultSettings: Settings = {
    locale: "en",
    save_window_state: true,
    dark_mode: false,
    playback: {
        biased: true,
        shares: [45, 30, 20, 5],
        memory: 100,
        stack_random_percentage: 30,
        skipped_percentage: 65,
        retry_count: 20,
        queue_finish_actions: ["continue", "continue"],
        quiet_hours: { enabled: false, from: "23:00", to: "08:00", pause: false, volume_percentage: 30 },
    },
    names: defaultNames,
    show_visualizer: true,
    show_image: true,
    show_rating: true,
    columns: ["name", "rating", "queue", "alternate"],
    error: false,
    error_message: "",
};

/**
 * Removes the settings cache older versions kept in the WebView's local storage.
 * The cache shadowed the settings file: it was read instead of the file whenever it existed,
 * and the development and release builds each had their own copy while sharing the file.
 */
const removeLegacySettingsCache = () => {
    try {
        globalThis.localStorage.removeItem("settings");
    } catch {
        // The local storage is not available; nothing to clean up.
    }
};

/**
 * Loads the application settings from the settings file.
 * @returns {Promise<Settings>} A promise to the application settings.
 */
const loadSettings = async () => {
    removeLegacySettingsCache();
    return (await invoke("load_settings")) as Settings;
};

/**
 * Saves the application settings into the settings file.
 * @param {Settings} settings The application settings to save into a file.
 * @returns {Promise<void>} A promise to save the application settings.
 * @throws {Error} If the backend reports that the settings could not be saved.
 */
const saveSettings = async (settings: Settings) => {
    const saved = (await invoke("save_settings", { config: settings })) as boolean;
    if (!saved) {
        throw new Error(i18next.t("saveFailed", { ns: "settings" }));
    }
};

/**
 * Custom hook that retrieves and manages application settings.
 *
 * @param {function} onErrorCallback - Callback function to notify of any errors.
 * @param {function} onSettingsSavedCallback - Callback function to notify when the settings are saved.
 * @return {array} An array containing the current settings, a boolean indicating if the settings are loaded, a function to update the settings, and a function to reload the settings.
 */
const useSettings = (
    onSettingsSavedCallback?: (setting: Settings) => void,
    onErrorCallback?: (error: Error | string | unknown) => void
): [Settings | null, boolean, (settings: Settings) => Promise<void>, () => Promise<Settings | null>] => {
    const [currentSettings, setCurrentSettings] = React.useState<Settings | null>(null);

    const reloadSettings = React.useCallback(async (): Promise<Settings | null> => {
        try {
            const settings = await loadSettings();
            if (settings.error) {
                // Report the error, but keep the application usable with the default
                // values the backend returns along with the error.
                onErrorCallback?.(new Error(settings.error_message));
                const fallback: Settings = { ...settings, error: false, error_message: "" };
                setCurrentSettings(fallback);
                return fallback;
            }
            setCurrentSettings(settings);
            return settings;
        } catch (error) {
            // The backend call failed; fall back to the defaults so the application stays usable.
            onErrorCallback?.(error);
            setCurrentSettings(defaultSettings);
            return defaultSettings;
        }
    }, [onErrorCallback]);

    const settingsLoaded = React.useMemo(() => {
        return currentSettings !== null;
    }, [currentSettings]);

    const updateSettings = React.useCallback(
        async (settings: Settings) => {
            try {
                await saveSettings(settings);
                setCurrentSettings(settings);
                onSettingsSavedCallback?.(settings);
            } catch (error) {
                onErrorCallback?.(error);
            }
        },
        [onErrorCallback, onSettingsSavedCallback]
    );

    React.useEffect(() => {
        void reloadSettings();
    }, [reloadSettings]);

    return [currentSettings, settingsLoaded, updateSettings, reloadSettings];
};

export { useSettings };
