import { describe, expect, it } from "vitest";
import { defaultShares, getAvoided, getShareLimit, moveShare, type Shares } from "./Shares";

describe("moving a share", () => {
    it("keeps the sum and the proportions", () => {
        expect(moveShare(defaultShares, 0, 0)).toEqual([0, 55, 36, 9]);
        expect(moveShare(defaultShares, 3, 100)).toEqual([0, 0, 0, 100]);
        let shares: Shares = defaultShares;
        for (let step = 0; step < 200; step++) {
            shares = moveShare(shares, step % 4, (step * 37) % 101);
            expect(shares.reduce((a, b) => a + b, 0)).toBe(100);
            expect(shares.every(share => share >= 0)).toBe(true);
        }
    });

    it("divides equally when the others are 0", () => {
        expect(moveShare([100, 0, 0, 0], 0, 40)).toEqual([40, 20, 20, 20]);
    });
});

it("limits the share of a small group", () => {
    // These were measured with the real selection.
    expect(getShareLimit(68, 9389, 200)).toBe(34);
    expect(getShareLimit(68, 9389, 500)).toBe(14);
    expect(getShareLimit(9000, 9389, 100)).toBe(100);
    expect(getShareLimit(3, 10, 100)).toBe(50);
    expect(getShareLimit(0, 0, 100)).toBe(0);
    expect(getAvoided(9, 100)).toBe(4);
});
