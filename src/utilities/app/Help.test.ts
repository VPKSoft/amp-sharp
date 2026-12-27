import { describe, expect, it } from "vitest";
import readme from "../../../README.md?raw";
import { getHelpHtml, getHelpLink, getHelpTitle, helpPages } from "./Help";

const files = import.meta.glob<string>("/help/*/*.md", { eager: true, query: "?raw", import: "default" });

const getCode = (text: string) => [...text.matchAll(/```.*?```/gs)].map(match => match[0]);

describe.each(["en", "fi"] as const)("the help in %s", locale => {
    it("has all pages in the contents", () => {
        const pages = Object.keys(files).filter(file => file.startsWith(`/help/${locale}/`));
        expect(pages.sort()).toEqual(helpPages.map(page => `/help/${locale}/${page}.md`).sort());
    });

    it.each(helpPages)("has a title, working links and images on the page %s", page => {
        expect(getHelpTitle(locale, page)).not.toBe(page);
        const html = getHelpHtml(locale, page);
        for (const [, href] of html.matchAll(/href="([^"]*)"/g)) {
            expect(getHelpLink(href), href).not.toBeNull();
        }
        // An image that doesn't exist has no address.
        expect(html).not.toContain('src=""');
    });

    it("converts WMA files with the same commands as the README", () => {
        const commands = getCode(readme).filter(code => code.includes("ffmpeg"));
        expect(commands).toHaveLength(3);
        expect(getCode(files[`/help/${locale}/convert-wma.md`])).toEqual(commands);
    });
});
