import { open } from "@tauri-apps/plugin-shell";
import { Menu, Modal } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import { useAntdToken } from "../../context/AntdThemeContext";
import { type Locales, type LocalizeFunction, useTranslate } from "../../localization/Localization";
import { getHelpHtml, getHelpLink, getHelpTitle, type HelpPage, helpPages } from "../../utilities/app/Help";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link HelpPopup} component.
 */
type HelpPopupProps = {
    onClose: () => void;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * The help in the language of the application. It works without the internet. Render this only when it is needed.
 * @param param0 The component props: {@link HelpPopupProps}.
 * @returns A component.
 */
let HelpPopup = ({ className, id, onClose, translate }: HelpPopupProps) => {
    const { token } = useAntdToken();
    const { i18n } = useTranslate();
    const locale = i18n.language as Locales;
    const [page, setPage] = React.useState<HelpPage>("index");
    const pageRef = React.useRef<HTMLElement>(null);

    const html = React.useMemo(() => ({ __html: getHelpHtml(locale, page) }), [locale, page]);
    const contents = React.useMemo(
        () => helpPages.map(name => ({ key: name, label: getHelpTitle(locale, name) })),
        [locale]
    );

    // biome-ignore lint/correctness/useExhaustiveDependencies: A new page is shown from its start.
    React.useEffect(() => {
        pageRef.current?.scrollTo(0, 0);
    }, [page]);

    // The page would otherwise replace the whole application.
    const onPageClick = React.useCallback((event: React.MouseEvent) => {
        const href = (event.target as Element).closest("a")?.getAttribute("href");
        if (!href) {
            return;
        }
        event.preventDefault();
        const link = getHelpLink(href);
        if (link?.type === "page") {
            setPage(link.page);
            pageRef.current?.focus();
        } else if (link?.type === "url") {
            void open(link.url);
        }
    }, []);

    const style = {
        "--help-border": token.colorBorderSecondary,
        "--help-code": token.colorFillTertiary,
        "--help-link": token.colorLink,
    } as React.CSSProperties;

    return (
        <Modal
            title={translate("helpTitle")}
            open
            centered
            width={1000}
            footer={null}
            onCancel={onClose}
            // The arrow keys scroll the page at once.
            afterOpenChange={visible => visible && pageRef.current?.focus()}
        >
            <div
                id={id}
                className={classNames("HelpPopup", className)}
                style={style}
            >
                <Menu
                    id={`${id}-contents`}
                    className="HelpPopup-contents"
                    items={contents}
                    selectedKeys={[page]}
                    onClick={({ key }) => setPage(key as HelpPage)}
                />
                <article
                    id={`${id}-page`}
                    ref={pageRef}
                    className="HelpPopup-page"
                    tabIndex={0}
                    onClick={onPageClick}
                    dangerouslySetInnerHTML={html}
                />
            </div>
        </Modal>
    );
};

HelpPopup = styled(HelpPopup)`
    display: flex;
    gap: 16px;
    height: 70vh;
    .HelpPopup-contents {
        flex: none;
        width: 250px;
        overflow-y: auto;
        background: none;
    }
    .HelpPopup-page {
        flex: 1;
        min-width: 0;
        padding-right: 12px;
        overflow-y: auto;
        outline: none;
        user-select: text;
    }
    .HelpPopup-page h1 {
        margin-top: 0;
        font-size: 22px;
        text-align: left;
    }
    .HelpPopup-page h2 {
        font-size: 17px;
    }
    .HelpPopup-page h3 {
        font-size: 14px;
    }
    .HelpPopup-page a {
        color: var(--help-link);
    }
    .HelpPopup-page img {
        max-width: 100%;
        border: 1px solid var(--help-border);
        border-radius: 6px;
    }
    .HelpPopup-page table {
        border-collapse: collapse;
    }
    .HelpPopup-page th,
    .HelpPopup-page td {
        padding: 4px 10px;
        border: 1px solid var(--help-border);
        text-align: left;
        vertical-align: top;
    }
    .HelpPopup-page li {
        margin: 4px 0;
    }
    .HelpPopup-page code,
    .HelpPopup-page kbd {
        padding: 1px 5px;
        border-radius: 4px;
        background: var(--help-code);
        font-family: Consolas, Menlo, monospace;
        font-size: 12px;
    }
    .HelpPopup-page kbd {
        border: 1px solid var(--help-border);
    }
    .HelpPopup-page pre {
        padding: 10px;
        overflow-x: auto;
        border-radius: 6px;
        background: var(--help-code);
    }
    .HelpPopup-page pre code {
        padding: 0;
        background: none;
    }
`;

export { HelpPopup };
