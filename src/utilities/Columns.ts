/** The columns of the track list. */
export type Column = "name" | "rating" | "queue" | "alternate";

const allColumns: Column[] = ["name", "rating", "queue", "alternate"];

/**
 * Makes the saved order usable: unknown and repeated names are left out, and missing columns are added to the end.
 */
export const getColumns = (saved: string[]): Column[] => {
    const known = saved.filter((name): name is Column => allColumns.includes(name as Column));
    return [...new Set([...known, ...allColumns])];
};
