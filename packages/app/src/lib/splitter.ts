import type { Splitter } from "circuitsim-wasm";

type BitOutputs = Splitter["bit_outputs"];

/** Assigns bits to outputs so that every output has about the same number of bits. */
export function splitEvenly(bitsize: number, outputs: number): BitOutputs {
    const count = Math.min(outputs, bitsize);
    return Array.from({ length: bitsize }, (_, bit) => Math.floor((bit * count) / bitsize));
}

export function countOutputs(bitOutputs: BitOutputs) {
    return Math.max(0, ...bitOutputs.map((output) => output ?? 0)) + 1;
}

/** Splits a group between a bit and the one above it, or joins their groups if they're different. */
export function toggleCut(bitOutputs: BitOutputs, bit: number): BitOutputs {
    const lower = bitOutputs[bit];
    const upper = bitOutputs[bit + 1];
    let end = bit + 1;
    while (end < bitOutputs.length && bitOutputs[end] === upper) end++;
    const isAbove = (i: number) => i > bit && i < end;

    if (lower === upper) {
        if (lower === undefined) return bitOutputs;
        // The upper bits get a new output right after this one
        return bitOutputs.map((output, i) =>
            output !== undefined && (output > lower || isAbove(i)) ? output + 1 : output,
        );
    }
    if (lower === undefined) {
        let start = bit;
        while (start > 0 && bitOutputs[start - 1] === undefined) start--;
        return bitOutputs.map((output, i) => (i >= start && i <= bit ? upper : output));
    }
    const joined = bitOutputs.map((output, i) => (isAbove(i) ? lower : output));
    if (upper === undefined || joined.includes(upper)) return joined;
    // Nothing is left in the upper output
    return joined.map((output) => (output !== undefined && output > upper ? output - 1 : output));
}

/** Lists the bits of each output from highest to lowest, like "7-4, 3-0". */
export function formatOutputs(bitOutputs: BitOutputs) {
    const outputs: [high: number, low: number][][] = Array.from(
        { length: countOutputs(bitOutputs) },
        () => [],
    );
    for (let bit = bitOutputs.length - 1; bit >= 0; bit--) {
        const output = bitOutputs[bit];
        if (output === undefined) continue;
        const range = outputs[output].at(-1);
        if (range?.[1] === bit + 1) range[1] = bit;
        else outputs[output].push([bit, bit]);
    }
    return outputs
        .map((ranges) =>
            ranges.map(([high, low]) => (high === low ? high : `${high}-${low}`)).join(" "),
        )
        .reverse()
        .join(", ");
}

/** Parses the format of {@link formatOutputs}, throws a message if it's invalid. */
export function parseOutputs(input: string, bitsize: number): BitOutputs {
    const bitOutputs: BitOutputs = Array.from({ length: bitsize }, () => undefined);
    const outputs = input
        .replace(/\s*[-:]\s*/g, "-")
        .split(",")
        .reverse();
    outputs.forEach((ranges, output) => {
        for (const range of ranges.trim().split(/\s+/)) {
            const match = /^(\d+)(?:-(\d+))?$/.exec(range);
            if (!match)
                throw `Enter the bits of each output, like "${formatOutputs(splitEvenly(bitsize, 2))}"`;
            const ends = [Number(match[1]), Number(match[2] ?? match[1])];
            if (Math.max(...ends) >= bitsize) throw `Enter bits from 0 to ${bitsize - 1}`;
            for (let bit = Math.min(...ends); bit <= Math.max(...ends); bit++) {
                if (bitOutputs[bit] !== undefined) throw `Bit ${bit} is in the list twice`;
                bitOutputs[bit] = output;
            }
        }
    });
    return bitOutputs;
}
