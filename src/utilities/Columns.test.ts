import { expect, it } from "vitest";
import { getColumns } from "./Columns";

it("repairs the saved columns", () => {
    expect(getColumns(["queue", "name", "alternate", "rating"])).toEqual(["queue", "name", "alternate", "rating"]);
    expect(getColumns(["queue", "wrong", "queue"])).toEqual(["queue", "name", "rating", "alternate"]);
    expect(getColumns([])).toEqual(["name", "rating", "queue", "alternate"]);
});
