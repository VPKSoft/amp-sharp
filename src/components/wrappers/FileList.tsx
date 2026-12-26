import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link FileList} component.
 */
type FileListProps = {
    title: string;
    files: string[];
} & CommonProps;

/**
 * Files that can be opened to view, or nothing if there are none.
 * @param param0 The component props: {@link FileListProps}.
 * @returns A component.
 */
let FileList = ({ className, id, title, files }: FileListProps) =>
    files.length === 0 ? null : (
        <details
            id={id}
            className={classNames("FileList", className)}
        >
            <summary>{title}</summary>
            <ul>
                {files.map(file => (
                    <li key={file}>{file}</li>
                ))}
            </ul>
        </details>
    );

FileList = styled(FileList)`
    ul {
        max-height: 160px;
        overflow-y: auto;
        overflow-wrap: anywhere;
        font-size: 12px;
    }
`;

export { FileList };
