import type { Splitter } from "circuitsim-wasm";

type BitFanouts = Splitter["bitFanouts"];

/** Assigns bits to fanouts so that every fanout has about the same number of bits. */
export function splitEvenly(bitsize: number, fanouts: number): BitFanouts {
    const count = Math.min(fanouts, bitsize);
    return Array.from({ length: bitsize }, (_, bit) => Math.floor((bit * count) / bitsize));
}

export function countFanouts(bitFanouts: BitFanouts) {
    return Math.max(0, ...bitFanouts.map((fanout) => fanout ?? 0)) + 1;
}

/** Splits a group between a bit and the one above it, or joins their groups if they're different. */
export function toggleCut(bitFanouts: BitFanouts, bit: number): BitFanouts {
    const lower = bitFanouts[bit];
    const upper = bitFanouts[bit + 1];
    let end = bit + 1;
    while (end < bitFanouts.length && bitFanouts[end] === upper) end++;
    const isAbove = (i: number) => i > bit && i < end;

    if (lower === upper) {
        if (lower === undefined) return bitFanouts;
        // The upper bits get a new fanout right after this one
        return bitFanouts.map((fanout, i) =>
            fanout !== undefined && (fanout > lower || isAbove(i)) ? fanout + 1 : fanout,
        );
    }
    if (lower === undefined) {
        let start = bit;
        while (start > 0 && bitFanouts[start - 1] === undefined) start--;
        return bitFanouts.map((fanout, i) => (i >= start && i <= bit ? upper : fanout));
    }
    const joined = bitFanouts.map((fanout, i) => (isAbove(i) ? lower : fanout));
    if (upper === undefined || joined.includes(upper)) return joined;
    // Nothing is left in the upper fanout
    return joined.map((fanout) => (fanout !== undefined && fanout > upper ? fanout - 1 : fanout));
}

/** Lists the bits of each fanout from highest to lowest, like "7-4, 3-0". */
export function formatFanouts(bitFanouts: BitFanouts) {
    const fanouts: [high: number, low: number][][] = Array.from(
        { length: countFanouts(bitFanouts) },
        () => [],
    );
    for (let bit = bitFanouts.length - 1; bit >= 0; bit--) {
        const fanout = bitFanouts[bit];
        if (fanout === undefined) continue;
        const range = fanouts[fanout].at(-1);
        if (range?.[1] === bit + 1) range[1] = bit;
        else fanouts[fanout].push([bit, bit]);
    }
    return fanouts
        .map((ranges) =>
            ranges.map(([high, low]) => (high === low ? high : `${high}-${low}`)).join(" "),
        )
        .reverse()
        .join(", ");
}

/** Parses the format of {@link formatFanouts}, throws a message if it's invalid. */
export function parseFanouts(input: string, bitsize: number): BitFanouts {
    const bitFanouts: BitFanouts = Array.from({ length: bitsize }, () => undefined);
    const fanouts = input
        .replace(/\s*[-:]\s*/g, "-")
        .split(",")
        .reverse();
    fanouts.forEach((ranges, fanout) => {
        for (const range of ranges.trim().split(/\s+/)) {
            const match = /^(\d+)(?:-(\d+))?$/.exec(range);
            if (!match)
                throw `Enter the bits of each fanout, like "${formatFanouts(splitEvenly(bitsize, 2))}"`;
            const ends = [Number(match[1]), Number(match[2] ?? match[1])];
            if (Math.max(...ends) >= bitsize) throw `Enter bits from 0 to ${bitsize - 1}`;
            for (let bit = Math.min(...ends); bit <= Math.max(...ends); bit++) {
                if (bitFanouts[bit] !== undefined) throw `Bit ${bit} is in the list twice`;
                bitFanouts[bit] = fanout;
            }
        }
    });
    return bitFanouts;
}
