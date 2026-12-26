/** The selected rows of a list. The rows are identified by their ids, so they stay selected when the list changes. */
export type Selection = {
    selected: ReadonlySet<number>;
    /** The row that the keyboard moves from. */
    focus: number | null;
    /** The other end of a selected range. */
    anchor: number | null;
};

export const emptySelection: Selection = { selected: new Set(), focus: null, anchor: null };

export const selectOne = (id: number): Selection => ({ selected: new Set([id]), focus: id, anchor: id });

export const selectAll = (selection: Selection, rows: number[]): Selection => ({
    ...selection,
    selected: new Set(rows),
});

const selectRange = (selection: Selection, rows: number[], id: number): Selection => {
    const anchor = rows.indexOf(selection.anchor ?? -1);
    const end = rows.indexOf(id);
    if (anchor < 0) {
        return selectOne(id);
    }
    const range = rows.slice(Math.min(anchor, end), Math.max(anchor, end) + 1);
    return { selected: new Set(range), focus: id, anchor: selection.anchor };
};

/**
 * Selects with the mouse.
 * @param rows The ids of the shown rows in order.
 * @param toggle Adds or removes only the row (Ctrl).
 * @param extend Selects from the previously clicked row to this one (Shift).
 */
export const clickRow = (
    selection: Selection,
    rows: number[],
    id: number,
    toggle: boolean,
    extend: boolean
): Selection => {
    if (extend) {
        return selectRange(selection, rows, id);
    }
    if (!toggle) {
        return selectOne(id);
    }
    const selected = new Set(selection.selected);
    if (!selected.delete(id)) {
        selected.add(id);
    }
    return { selected, focus: id, anchor: id };
};

/** Moves with the keyboard. If the focused row isn't shown, the first row is selected. */
export const moveSelection = (selection: Selection, rows: number[], step: number, extend: boolean): Selection => {
    if (rows.length === 0) {
        return selection;
    }
    const index = rows.indexOf(selection.focus ?? -1);
    if (index < 0) {
        return selectOne(rows[0]);
    }
    const id = rows[Math.min(Math.max(index + step, 0), rows.length - 1)];
    return extend ? selectRange(selection, rows, id) : selectOne(id);
};

/** Selects the row that takes the place of the selected rows when they are removed. */
export const selectAfterRemoval = (selection: Selection, rows: number[]): Selection => {
    const last = rows.findLastIndex(id => selection.selected.has(id));
    const next = rows[last + 1] ?? rows.findLast(id => !selection.selected.has(id));
    return next === undefined ? emptySelection : selectOne(next);
};
