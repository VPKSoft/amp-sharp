import type { IconProp } from "@fortawesome/fontawesome-svg-core";
import {
    faArrowsRotate,
    faArrowUpFromBracket,
    faBook,
    faBoxArchive,
    faCircleQuestion,
    faCompactDisc,
    faDoorOpen,
    faFile,
    faFileAudio,
    faFileImport,
    faFloppyDisk,
    faFolderPlus,
    faGear,
    faInfo,
    faLayerGroup,
    faListOl,
    faMagnifyingGlass,
    faRectangleList,
    faRotateLeft,
    faScrewdriverWrench,
    faShuffle,
    faTags,
    faTrash,
} from "@fortawesome/free-solid-svg-icons";
import { FontAwesomeIcon } from "@fortawesome/react-fontawesome";
import * as React from "react";
import type { LocalizeFunction } from "../localization/Localization";
import type { MenuItems } from "./AppMenu";

export const appMenuItems = (localize?: LocalizeFunction): MenuItems => [
    {
        key: "fileMenu",
        label: localize?.("fileMenu") ?? "File",
        icon: <FontAwesomeIcon icon={faFile as IconProp} />,
        children: [
            {
                key: "addFiles",
                label: localize?.("addFiles") ?? "addFiles",
                icon: <FontAwesomeIcon icon={faFileAudio as IconProp} />,
            },
            {
                key: "addFolder",
                label: localize?.("addFolder") ?? "addFolder",
                icon: <FontAwesomeIcon icon={faFolderPlus as IconProp} />,
            },
            {
                key: "albums",
                label: localize?.("albums") ?? "albums",
                icon: <FontAwesomeIcon icon={faCompactDisc as IconProp} />,
            },
            {
                key: "trackInfo",
                label: localize?.("trackInfo") ?? "trackInfo",
                icon: <FontAwesomeIcon icon={faTags as IconProp} />,
            },
            { type: "divider" },
            {
                key: "importMenu",
                label: localize?.("importMenu") ?? "importMenu",
                icon: <FontAwesomeIcon icon={faFileImport as IconProp} />,
            },
            {
                key: "backUp",
                label: localize?.("backUp") ?? "backUp",
                icon: <FontAwesomeIcon icon={faBoxArchive as IconProp} />,
            },
            {
                key: "restore",
                label: localize?.("restore") ?? "restore",
                icon: <FontAwesomeIcon icon={faRotateLeft as IconProp} />,
            },
            { type: "divider" },
            {
                key: "exitMenu",
                label: localize?.("exitMenu") ?? "Exit",
                icon: <FontAwesomeIcon icon={faDoorOpen as IconProp} />,
            },
        ],
    },
    {
        key: "queueMenu",
        label: localize?.("queueMenu") ?? "Queue",
        icon: <FontAwesomeIcon icon={faListOl as IconProp} />,
        children: [
            {
                key: "saveQueue",
                label: localize?.("saveQueue") ?? "saveQueue",
                icon: <FontAwesomeIcon icon={faFloppyDisk as IconProp} />,
            },
            {
                key: "savedQueues",
                label: localize?.("savedQueues") ?? "savedQueues",
                icon: <FontAwesomeIcon icon={faRectangleList as IconProp} />,
            },
            { type: "divider" },
            {
                key: "clearQueue",
                label: localize?.("clearQueue") ?? "clearQueue",
                icon: <FontAwesomeIcon icon={faTrash as IconProp} />,
            },
            {
                key: "scrambleQueue",
                label: localize?.("scrambleQueue") ?? "scrambleQueue",
                icon: <FontAwesomeIcon icon={faShuffle as IconProp} />,
            },
            {
                key: "stashQueue",
                label: localize?.("stashQueue") ?? "stashQueue",
                icon: <FontAwesomeIcon icon={faLayerGroup as IconProp} />,
            },
            {
                key: "popStash",
                label: localize?.("popStash") ?? "popStash",
                icon: <FontAwesomeIcon icon={faArrowUpFromBracket as IconProp} />,
            },
        ],
    },
    {
        key: "toolsMenu",
        label: localize?.("toolsMenu") ?? "Tools",
        icon: <FontAwesomeIcon icon={faScrewdriverWrench as IconProp} />,
        children: [
            {
                key: "preferencesMenu",
                label: localize?.("preferences") ?? "Preferences",
                icon: <FontAwesomeIcon icon={faGear as IconProp} />,
            },
            {
                key: "updateTags",
                label: localize?.("updateTags") ?? "updateTags",
                icon: <FontAwesomeIcon icon={faArrowsRotate as IconProp} />,
            },
            {
                key: "findMoved",
                label: localize?.("findMoved") ?? "findMoved",
                icon: <FontAwesomeIcon icon={faMagnifyingGlass as IconProp} />,
            },
        ],
    },
    {
        key: "helpMenu",
        label: localize?.("helpMenu") ?? "Help",
        icon: <FontAwesomeIcon icon={faCircleQuestion as IconProp} />,
        children: [
            {
                key: "help",
                label: localize?.("help") ?? "Help",
                icon: <FontAwesomeIcon icon={faBook as IconProp} />,
            },
            {
                key: "aboutMenu",
                label: localize?.("aboutMenu") ?? "About",
                icon: <FontAwesomeIcon icon={faInfo as IconProp} />,
            },
        ],
    },
];

/** The items that the main page handles. The names are those of its actions. */
export type MainMenuKeys =
    | "addFiles"
    | "addFolder"
    | "albums"
    | "backUp"
    | "clearQueue"
    | "findMoved"
    | "help"
    | "importMenu"
    | "popStash"
    | "restore"
    | "savedQueues"
    | "saveQueue"
    | "scrambleQueue"
    | "stashQueue"
    | "trackInfo"
    | "updateTags";

export type MenuKeys =
    | MainMenuKeys
    | "fileMenu"
    | "queueMenu"
    | "toolsMenu"
    | "helpMenu"
    | "aboutMenu"
    | "exitMenu"
    | "preferencesMenu"
    | "menuDrawer";
