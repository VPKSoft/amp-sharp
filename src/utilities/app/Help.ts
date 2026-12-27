import { marked } from "marked";
import type { Locales } from "../../localization/Localization";

/** The pages of the help in the order of the contents. They are the files in `help/en` and `help/fi`. */
const helpPages = [
    "index",
    "main-window",
    "music-and-albums",
    "track-information",
    "queues",
    "preferences",
    "shortcuts",
    "data",
    "convert-wma",
] as const;

type HelpPage = (typeof helpPages)[number];

/** What a link in the help does. */
type HelpLink = { type: "page"; page: HelpPage } | { type: "url"; url: string };

const texts = import.meta.glob<string>("/help/*/*.md", { eager: true, query: "?raw", import: "default" });
const images = import.meta.glob<string>("/help/*/images/*.png", { eager: true, query: "?url", import: "default" });

const getText = (locale: Locales, page: HelpPage) => texts[`/help/${locale}/${page}.md`] ?? "";

/** The title of the page, which is its first line. */
const getHelpTitle = (locale: Locales, page: HelpPage) => /^# (.+)/.exec(getText(locale, page))?.[1] ?? page;

/** The page as HTML with the addresses of the images in the application. */
const getHelpHtml = (locale: Locales, page: HelpPage) =>
    marked
        .parse(getText(locale, page), { async: false })
        .replace(/src="(images\/[^"]+)"/g, (_, image: string) => `src="${images[`/help/${locale}/${image}`] ?? ""}"`);

/** Finds out where a link leads. Unknown links do nothing. */
const getHelpLink = (href: string): HelpLink | null => {
    if (/^https:\/\//.test(href)) {
        return { type: "url", url: href };
    }
    const page = helpPages.find(name => `${name}.md` === href);
    return page ? { type: "page", page } : null;
};

export type { HelpLink, HelpPage };
export { getHelpHtml, getHelpLink, getHelpTitle, helpPages };
