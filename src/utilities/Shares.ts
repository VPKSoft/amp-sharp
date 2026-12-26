export type Shares = [number, number, number, number];

/** The defaults of `Shares` in `selection.rs`. */
export const defaultShares: Shares = [45, 30, 20, 5];

/**
 * Moves the slider of one group. The others change in proportion to their current values, so that the sum stays 100.
 * This does the same as `Shares::set` in `selection.rs`.
 */
export const moveShare = (shares: Shares, index: number, value: number): Shares => {
    const percentage = Math.min(100, Math.max(0, Math.round(value)));
    let others = shares.map((share, i) => (i === index ? 0 : share));
    if (others.every(share => share === 0)) {
        others = others.map((_, i) => (i === index ? 0 : 1));
    }
    const result = divide(100 - percentage, others);
    result[index] = percentage;
    return result as Shares;
};

/**
 * The largest share a group can really get. A played file isn't repeated before `memory` others are played, so a small
 * group runs out of tracks.
 * @param size The number of tracks in the group.
 * @param total The number of tracks in the album.
 * @param memory The number of last played files that aren't selected.
 */
export const getShareLimit = (size: number, total: number, memory: number) =>
    Math.min(100, Math.round((size / (getAvoided(total, memory) + 1)) * 100));

/** The number of last played files that really aren't selected: at most half of the album. */
export const getAvoided = (total: number, memory: number) => Math.min(memory, Math.floor(total / 2));

/** Divides the total into whole numbers in proportion to the values. */
const divide = (total: number, values: number[]) => {
    const sum = values.reduce((a, b) => a + b, 0);
    const exact = values.map(value => (total * value) / sum);
    const result = exact.map(Math.floor);
    // The rest goes to those that lost most in the rounding.
    const order = exact.map((value, i) => ({ i, lost: value - result[i] })).sort((a, b) => b.lost - a.lost);
    const rest = total - result.reduce((a, b) => a + b, 0);
    for (const { i } of order.slice(0, rest)) {
        result[i] += 1;
    }
    return result;
};
