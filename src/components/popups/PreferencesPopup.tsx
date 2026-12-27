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

import { Alert, Button, Checkbox, Input, InputNumber, Modal, Radio, Select, Slider, Tabs } from "antd";
import type { CheckboxChangeEvent } from "antd/es/checkbox";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { currentLocales, type Locales, type LocalizeFunction } from "../../localization/Localization";
import { getGroupSizes, type NamePreview, previewNames } from "../../utilities/app/Library";
import {
    defaultNames,
    type NameSettings,
    type PlaybackSettings,
    type QueueFinishAction,
    type Settings,
} from "../../utilities/app/Settings";
import { defaultShares, getAvoided, getShareLimit, moveShare } from "../../utilities/Shares";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link PreferencesPopup} component.
 */
type PreferencesPopupProps = {
    /** A value indicating whether this popup is visible. */
    visible: boolean;
    /** The current program settings. */
    settings: Settings;
    /** A call back to toggle the dark mode. */
    toggleDarkMode: (antdTheme: "light" | "dark") => void;
    /** A call back to update the settings. */
    updateSettings: (settings: Settings) => Promise<void>;
    /** A call back to close the popup. */
    onClose: () => void;
    /** The function to get the localized string. */
    translate: LocalizeFunction;
} & CommonProps;

/**
 * A component to set the application preferences.
 * @param param0 The component props: {@link PreferencesPopupProps}.
 * @returns A component.
 */
let PreferencesPopup = ({
    className,
    id,
    visible,
    settings,
    toggleDarkMode,
    onClose,
    updateSettings,
    translate,
}: PreferencesPopupProps) => {
    const [settingsInternal, setSettingsInternal] = React.useState<Settings>(settings);

    React.useEffect(() => {
        setSettingsInternal(settings);
    }, [settings]);

    // Memoize the popup title.
    const title = React.useMemo(() => translate("preferences"), [translate]);

    // Save the locale Lookup value into the internal state.
    const onLocaleValueChanged = React.useCallback(
        (value: string) => {
            const valueNew = value as Locales;
            setSettingsInternal({ ...settingsInternal, locale: valueNew });
        },
        [settingsInternal]
    );

    const setSaveWindowState = React.useCallback(
        (e: CheckboxChangeEvent) => {
            setSettingsInternal({ ...settingsInternal, save_window_state: e.target.checked === true });
        },
        [settingsInternal]
    );

    const setDarkMode = React.useCallback(
        (e: CheckboxChangeEvent) => {
            toggleDarkMode(e.target.checked === true ? "dark" : "light");
            setSettingsInternal({ ...settingsInternal, dark_mode: e.target.checked === true });
        },
        [settingsInternal, toggleDarkMode]
    );

    const setSettings = React.useCallback((changes: Partial<Settings>) => {
        setSettingsInternal(value => ({ ...value, ...changes }));
    }, []);

    const setPlayback = React.useCallback((changes: Partial<PlaybackSettings>) => {
        setSettingsInternal(value => ({ ...value, playback: { ...value.playback, ...changes } }));
    }, []);

    const setNames = React.useCallback((changes: Partial<NameSettings>) => {
        setSettingsInternal(value => ({ ...value, names: { ...value.names, ...changes } }));
    }, []);

    // The OK button was clicked.
    const onOkClick = React.useCallback(() => {
        void updateSettings(settingsInternal).then(() => {
            onClose();
        });
    }, [onClose, settingsInternal, updateSettings]);

    // The Cancel button was clicked.
    const onCancelClick = React.useCallback(() => {
        onClose();
    }, [onClose]);

    return (
        <Modal
            title={title}
            open={visible}
            width={600}
            centered
            onCancel={onCancelClick}
            keyboard
            destroyOnHidden
            footer={null}
        >
            <div
                id={id}
                className={classNames("PreferencesPopup", className)}
            >
                <Tabs
                    id={`${id}-tabs`}
                    className="PreferencesPopup-tabs"
                    items={[
                        {
                            key: "general",
                            label: translate("generalTab"),
                            children: (
                                <table>
                                    <tbody>
                                        <tr>
                                            <td>
                                                <div>{translate("language")}</div>
                                            </td>
                                            <td>
                                                <Select
                                                    className="Select-width"
                                                    options={currentLocales}
                                                    fieldNames={{ label: "name", value: "code" }}
                                                    onChange={onLocaleValueChanged}
                                                    value={settingsInternal.locale}
                                                />
                                            </td>
                                        </tr>
                                        <tr>
                                            <td>
                                                <div>{translate("saveWindowPosition")}</div>
                                            </td>
                                            <td>
                                                <Checkbox
                                                    checked={settingsInternal.save_window_state}
                                                    onChange={setSaveWindowState}
                                                />
                                            </td>
                                        </tr>
                                        <tr>
                                            <td>
                                                <div>{translate("darkMode")}</div>
                                            </td>
                                            <td>
                                                <Checkbox
                                                    checked={settingsInternal.dark_mode}
                                                    onChange={setDarkMode}
                                                />
                                            </td>
                                        </tr>
                                        <tr>
                                            <td>
                                                <div>{translate("showVisualizer")}</div>
                                            </td>
                                            <td>
                                                <Checkbox
                                                    id={`${id}-show_visualizer`}
                                                    aria-label={translate("showVisualizer")}
                                                    checked={settingsInternal.show_visualizer}
                                                    onChange={e => setSettings({ show_visualizer: e.target.checked })}
                                                />
                                            </td>
                                        </tr>
                                        <tr>
                                            <td>
                                                <div>{translate("showImage")}</div>
                                            </td>
                                            <td>
                                                <Checkbox
                                                    id={`${id}-show_image`}
                                                    aria-label={translate("showImage")}
                                                    checked={settingsInternal.show_image}
                                                    onChange={e => setSettings({ show_image: e.target.checked })}
                                                />
                                            </td>
                                        </tr>
                                        <tr>
                                            <td>
                                                <div>{translate("showRating")}</div>
                                            </td>
                                            <td>
                                                <Checkbox
                                                    id={`${id}-show_rating`}
                                                    aria-label={translate("showRating")}
                                                    checked={settingsInternal.show_rating}
                                                    onChange={e => setSettings({ show_rating: e.target.checked })}
                                                />
                                            </td>
                                        </tr>
                                    </tbody>
                                </table>
                            ),
                        },
                        {
                            key: "playback",
                            label: translate("playbackTab"),
                            children: (
                                <PlaybackTab
                                    id={`${id}-playback`}
                                    playback={settingsInternal.playback}
                                    onChange={setPlayback}
                                    translate={translate}
                                />
                            ),
                        },
                        {
                            key: "quiet",
                            label: translate("quietTab"),
                            children: (
                                <QuietHoursTab
                                    id={`${id}-quiet`}
                                    playback={settingsInternal.playback}
                                    onChange={setPlayback}
                                    translate={translate}
                                />
                            ),
                        },
                        {
                            key: "names",
                            label: translate("namesTab"),
                            children: (
                                <NamesTab
                                    id={`${id}-names`}
                                    names={settingsInternal.names}
                                    onChange={setNames}
                                    translate={translate}
                                />
                            ),
                        },
                    ]}
                />
                <div className="Popup-ButtonRow">
                    <Button
                        id={`${id}-ok`}
                        type="primary"
                        onClick={onOkClick}
                    >
                        {translate("ok")}
                    </Button>
                    <Button
                        id={`${id}-cancel`}
                        onClick={onCancelClick}
                    >
                        {translate("cancel")}
                    </Button>
                </div>
            </div>
        </Modal>
    );
};

PreferencesPopup = styled(PreferencesPopup)`
    display: flex;
    flex-direction: column;
    height: 100%;
    .Popup-content {
        height: 100%;
    }
    .Popup-ButtonRow {
        display: flex;
        width: 100%;
        flex-direction: row;
        justify-content: flex-end;
        gap: 8px;
        margin-top: 12px;
    }
    .Select-width {
        width: 300px;
    }
    .PreferencesPopup-tabs .ant-tabs-content {
        height: 50vh;
        overflow-y: auto;
        padding-right: 8px;
    }
    td:first-child {
        padding-right: 16px;
    }
`;

type PlaybackTabProps = {
    playback: PlaybackSettings;
    onChange: (changes: Partial<PlaybackSettings>) => void;
    translate: LocalizeFunction;
} & CommonProps;

/** The shares of the random selection and what happens during the playback. */
let PlaybackTab = ({ className, id, playback, onChange, translate }: PlaybackTabProps) => {
    const [sizes, setSizes] = React.useState<number[] | null>(null);
    React.useEffect(() => {
        getGroupSizes().then(setSizes, () => undefined);
    }, []);
    const total = sizes?.reduce((a, b) => a + b, 0) ?? 0;

    const actions: { value: QueueFinishAction; label: string }[] = [
        { value: "continue", label: translate("finishContinue") },
        { value: "stop", label: translate("finishStop") },
        { value: "pop_stash", label: translate("finishPopStash") },
        { value: "quit", label: translate("finishQuit") },
    ];
    const [firstAction, secondAction] = playback.queue_finish_actions;

    const numbers = [
        { key: "memory", label: translate("memory"), min: 100, max: 500, step: 50 },
        { key: "skipped_percentage", label: translate("skippedPercentage"), min: 0, max: 100, step: 5 },
        { key: "stack_random_percentage", label: translate("stackRandom"), min: 0, max: 100, step: 5 },
        { key: "retry_count", label: translate("retryCount"), min: 1, max: 1000, step: 1 },
    ] as const;

    return (
        <div
            id={id}
            className={classNames("PlaybackTab", className)}
        >
            <Checkbox
                id={`${id}-biased`}
                checked={playback.biased}
                onChange={event => onChange({ biased: event.target.checked })}
            >
                {translate("biased")}
            </Checkbox>
            <p>{translate("biasedInfo")}</p>
            {groups.map((group, index) => {
                const share = playback.shares[index];
                const limit = sizes && getShareLimit(sizes[index], total, playback.memory);
                return (
                    <div key={group}>
                        <div className="PlaybackTab-share">
                            <span>{translate(group)}</span>
                            <span
                                id={`${id}-share-value-${index}`}
                                className="PlaybackTab-percentage"
                            >
                                {share} %
                            </span>
                        </div>
                        <Slider
                            id={`${id}-share-${index}`}
                            ariaLabelForHandle={translate(group)}
                            disabled={!playback.biased}
                            value={share}
                            tooltip={{ open: false }}
                            onChange={value => onChange({ shares: moveShare(playback.shares, index, value) })}
                        />
                        {sizes && (
                            <div className="PlaybackTab-info">
                                {translate("groupSize", undefined, { count: sizes[index] })}
                                {playback.biased && limit !== null && sizes[index] > 0 && limit < share && (
                                    <strong id={`${id}-limit-${index}`}>
                                        {" "}
                                        {translate("groupLimit", undefined, {
                                            percentage: limit,
                                            memory: getAvoided(total, playback.memory),
                                        })}
                                    </strong>
                                )}
                            </div>
                        )}
                    </div>
                );
            })}
            <Button
                id={`${id}-default-shares`}
                disabled={!playback.biased}
                onClick={() => onChange({ shares: defaultShares })}
            >
                {translate("defaultShares")}
            </Button>
            <div className="PlaybackTab-grid">
                {numbers.map(({ key, label, ...limits }) => (
                    <React.Fragment key={key}>
                        <label htmlFor={`${id}-${key}`}>{label}</label>
                        <InputNumber
                            id={`${id}-${key}`}
                            {...limits}
                            precision={0}
                            value={playback[key]}
                            onChange={value => value !== null && onChange({ [key]: value })}
                        />
                    </React.Fragment>
                ))}
                <label htmlFor={`${id}-finish`}>{translate("finishAction")}</label>
                <Select
                    id={`${id}-finish`}
                    value={firstAction}
                    options={actions}
                    onChange={value => onChange({ queue_finish_actions: [value, secondAction] })}
                />
                {firstAction === "pop_stash" && (
                    <>
                        <label htmlFor={`${id}-finish-second`}>{translate("finishActionStashEmpty")}</label>
                        <Select
                            id={`${id}-finish-second`}
                            value={secondAction === "pop_stash" ? "continue" : secondAction}
                            options={actions.filter(action => action.value !== "pop_stash")}
                            onChange={value => onChange({ queue_finish_actions: [firstAction, value] })}
                        />
                    </>
                )}
            </div>
        </div>
    );
};

PlaybackTab = styled(PlaybackTab)`
    .PlaybackTab-share {
        display: flex;
        justify-content: space-between;
    }
    .PlaybackTab-percentage {
        font-variant-numeric: tabular-nums;
    }
    .PlaybackTab-info {
        margin: -4px 0 12px;
        font-size: 12px;
    }
    .PlaybackTab-grid {
        display: grid;
        grid-template-columns: max-content 1fr;
        align-items: center;
        gap: 8px 16px;
        margin-top: 16px;
    }
`;

/** The names of the groups in the order of the shares. */
const groups = ["groupHigh", "groupFinished", "groupNew", "groupLow"] as const;

/** Pausing or lowering the volume at certain times. */
let QuietHoursTab = ({ className, id, playback, onChange, translate }: PlaybackTabProps) => {
    const quiet = playback.quiet_hours;
    const change = (changes: Partial<PlaybackSettings["quiet_hours"]>) =>
        onChange({ quiet_hours: { ...quiet, ...changes } });
    return (
        <div
            id={id}
            className={classNames("QuietHoursTab", className)}
        >
            <Checkbox
                id={`${id}-enabled`}
                checked={quiet.enabled}
                onChange={event => change({ enabled: event.target.checked })}
            >
                {translate("quietEnabled")}
            </Checkbox>
            <div className="QuietHoursTab-row">
                {(["from", "to"] as const).map(key => (
                    <React.Fragment key={key}>
                        <label htmlFor={`${id}-${key}`}>{translate(key === "from" ? "quietFrom" : "quietTo")}</label>
                        <Input
                            id={`${id}-${key}`}
                            type="time"
                            disabled={!quiet.enabled}
                            value={quiet[key]}
                            onChange={event => event.target.value && change({ [key]: event.target.value })}
                        />
                    </React.Fragment>
                ))}
            </div>
            <Radio.Group
                id={`${id}-action`}
                aria-label={translate("quietAction")}
                disabled={!quiet.enabled}
                value={quiet.pause}
                options={[
                    { label: translate("quietPause"), value: true },
                    { label: translate("quietLower"), value: false },
                ]}
                onChange={event => change({ pause: event.target.value === true })}
            />
            {!quiet.pause && (
                <div className="QuietHoursTab-row">
                    <label htmlFor={`${id}-volume`}>{translate("quietVolume")}</label>
                    <InputNumber
                        id={`${id}-volume`}
                        min={0}
                        max={100}
                        step={5}
                        disabled={!quiet.enabled}
                        value={quiet.volume_percentage}
                        onChange={value => value !== null && change({ volume_percentage: value })}
                    />
                </div>
            )}
        </div>
    );
};

QuietHoursTab = styled(QuietHoursTab)`
    display: flex;
    flex-direction: column;
    gap: 16px;
    .QuietHoursTab-row {
        display: flex;
        align-items: center;
        gap: 8px;
    }
    .QuietHoursTab-row input[type="time"] {
        width: 120px;
    }
`;

type NamesTabProps = {
    names: NameSettings;
    onChange: (changes: Partial<NameSettings>) => void;
    translate: LocalizeFunction;
} & CommonProps;

/** How the names of the tracks are formed, with examples from the current album. */
let NamesTab = ({ className, id, names, onChange, translate }: NamesTabProps) => {
    const [preview, setPreview] = React.useState<NamePreview | null>(null);
    React.useEffect(() => {
        let active = true;
        // Not for every letter.
        const timer = setTimeout(() => {
            previewNames(names).then(
                result => active && setPreview(result),
                () => undefined
            );
        }, 200);
        return () => {
            active = false;
            clearTimeout(timer);
        };
    }, [names]);

    return (
        <div
            id={id}
            className={classNames("NamesTab", className)}
        >
            <label htmlFor={`${id}-template`}>{translate("nameTemplate")}</label>
            <div className="NamesTab-row">
                <Input
                    id={`${id}-template`}
                    value={names.template}
                    spellCheck={false}
                    onChange={event => onChange({ template: event.target.value })}
                />
                <Button
                    id={`${id}-default`}
                    onClick={() => onChange(defaultNames)}
                >
                    {translate("defaultValue")}
                </Button>
            </div>
            <div className="NamesTab-info">{translate("nameTemplateInfo")}</div>
            {preview && preview.unknown.length > 0 && (
                <Alert
                    id={`${id}-unknown`}
                    type="warning"
                    title={translate("nameUnknown", undefined, { names: preview.unknown.join(", ") }, false)}
                />
            )}
            <div className="NamesTab-row">
                <label htmlFor={`${id}-minimum`}>{translate("nameMinimum")}</label>
                <InputNumber
                    id={`${id}-minimum`}
                    min={0}
                    max={100}
                    precision={0}
                    value={names.minimum_length}
                    onChange={value => value !== null && onChange({ minimum_length: value })}
                />
            </div>
            <Checkbox
                id={`${id}-letters`}
                checked={names.require_letters}
                onChange={event => onChange({ require_letters: event.target.checked })}
            >
                {translate("nameLetters")}
            </Checkbox>
            {preview && preview.names.length > 0 && (
                <div id={`${id}-preview`}>
                    <strong>{translate("namePreview")}</strong>
                    {preview.names.map((name, index) => (
                        <div key={index}>{name}</div>
                    ))}
                </div>
            )}
        </div>
    );
};

NamesTab = styled(NamesTab)`
    display: flex;
    flex-direction: column;
    gap: 12px;
    .NamesTab-row {
        display: flex;
        align-items: center;
        gap: 8px;
    }
    .NamesTab-info {
        font-size: 12px;
    }
`;

export { PreferencesPopup };
