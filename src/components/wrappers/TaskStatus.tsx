import { Alert, Button, Progress } from "antd";
import classNames from "classnames";
import * as React from "react";
import { styled } from "styled-components";
import type { Task } from "../../hooks/UseTask";
import type { LocalizeFunction } from "../../localization/Localization";
import { cancelTask } from "../../utilities/app/Library";
import type { CommonProps } from "../Types";

/**
 * The props for the {@link TaskStatus} component.
 */
type TaskStatusProps = {
    task: Task;
    translate: LocalizeFunction;
} & CommonProps;

/**
 * The progress of a slow task with a button to cancel it, or the reason why it failed.
 * @param param0 The component props: {@link TaskStatusProps}.
 * @returns A component.
 */
let TaskStatus = ({ className, id, task, translate }: TaskStatusProps) => {
    const { running, progress, error } = task;
    if (error !== null) {
        return (
            <Alert
                id={id}
                className={className}
                type="error"
                title={translate("operationFailed", undefined, { error }, false)}
            />
        );
    }
    if (!running) {
        return null;
    }
    const total = progress?.total ?? null;
    const done = progress?.done ?? 0;
    return (
        <div
            id={id}
            className={classNames("TaskStatus", className)}
        >
            <Progress
                percent={total ? Math.floor((done / total) * 100) : 0}
                status="active"
            />
            <div className="TaskStatus-row">
                <span>
                    {total === null
                        ? translate("taskSearching", undefined, { count: done })
                        : translate("taskProgress", undefined, { done, total })}
                </span>
                <Button
                    id={`${id}-cancel`}
                    onClick={() => void cancelTask()}
                >
                    {translate("cancel")}
                </Button>
            </div>
        </div>
    );
};

TaskStatus = styled(TaskStatus)`
    .TaskStatus-row {
        display: flex;
        justify-content: space-between;
        align-items: center;
    }
`;

export { TaskStatus };
