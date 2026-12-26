import { expect, it } from "vitest";
import {
    clickRow,
    emptySelection,
    moveSelection,
    type Selection,
    selectAfterRemoval,
    selectAll,
    selectOne,
} from "./Selection";

const rows = [5, 3, 9, 1, 7];
const ids = (selection: Selection) => rows.filter(id => selection.selected.has(id));

it("selects with the mouse", () => {
    let selection = clickRow(emptySelection, rows, 3, false, false);
    expect(ids(selection)).toEqual([3]);
    selection = clickRow(selection, rows, 1, false, true);
    expect(ids(selection)).toEqual([3, 9, 1]);
    // The range is still from the first clicked row.
    selection = clickRow(selection, rows, 5, false, true);
    expect(ids(selection)).toEqual([5, 3]);
    selection = clickRow(selection, rows, 7, true, false);
    selection = clickRow(selection, rows, 3, true, false);
    expect(ids(selection)).toEqual([5, 7]);
});

it("moves with the keyboard and stops at the ends", () => {
    let selection = moveSelection(emptySelection, rows, 1, false);
    expect(ids(selection)).toEqual([5]);
    selection = moveSelection(selection, rows, 2, false);
    expect(ids(selection)).toEqual([9]);
    selection = moveSelection(selection, rows, 100, true);
    expect(ids(selection)).toEqual([9, 1, 7]);
    selection = moveSelection(selection, rows, Number.NEGATIVE_INFINITY, true);
    expect(ids(selection)).toEqual([5, 3, 9]);
    expect(moveSelection(selection, [], 1, false)).toBe(selection);
});

it("starts from the first row when the focused one isn't shown", () => {
    expect(moveSelection(selectOne(3), [9, 1], 1, false)).toEqual(selectOne(9));
    expect(clickRow(selectOne(3), [9, 1], 1, false, true)).toEqual(selectOne(1));
});

it("selects all", () => {
    expect(ids(selectAll(selectOne(3), rows))).toEqual(rows);
});

it("stays in place when rows are removed", () => {
    const select = (...selected: number[]) => ({ ...selectOne(selected[0]), selected: new Set(selected) });
    expect(selectAfterRemoval(select(3), rows)).toEqual(selectOne(9));
    expect(selectAfterRemoval(select(5, 9), rows)).toEqual(selectOne(1));
    expect(selectAfterRemoval(select(3, 1, 7), rows)).toEqual(selectOne(9));
    expect(selectAfterRemoval(select(...rows), rows)).toEqual(emptySelection);
});
