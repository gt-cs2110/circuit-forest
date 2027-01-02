import type { ComponentProps, Gate } from "circuitsim-wasm";
import { countOutputs, splitEvenly } from "./splitter";

export const gateKinds = [
    "And",
    "Or",
    "Xor",
    "Nand",
    "Nor",
    "Xnor",
] as const satisfies Gate["kind"][];

const orientation = "East";
const handedness = "DownRight";
const bitsize = 1;

export const palette: { category: string; items: ComponentProps[] }[] = [
    {
        category: "Wiring",
        items: [
            { type: "Pin", is_input: true, bitsize, orientation },
            { type: "Pin", is_input: false, bitsize, orientation: "West" },
            { type: "Constant", value: "0", orientation },
            { type: "Probe", orientation: "South" },
            {
                type: "Splitter",
                bitsize: 2,
                bit_outputs: splitEvenly(2, 2),
                orientation,
                handedness: "TopLeft",
            },
            { type: "Tunnel", orientation },
            { type: "Power" },
            { type: "Ground" },
        ],
    },
    {
        category: "Gates",
        items: [
            ...gateKinds.map(
                (kind) => ({ type: "Gate", kind, bitsize, n_inputs: 2, orientation }) as const,
            ),
            { type: "Not", bitsize, orientation },
            { type: "TriState", bitsize, orientation, handedness },
        ],
    },
    {
        category: "Plexers",
        items: [
            { type: "Mux", bitsize, selsize: 1, orientation, handedness },
            { type: "Demux", bitsize, selsize: 1, orientation, handedness },
            { type: "Decoder", selsize: 1, orientation, handedness },
        ],
    },
    {
        category: "Arithmetic",
        items: [
            { type: "Adder", bitsize, orientation },
            { type: "Subtractor", bitsize, orientation },
            { type: "Multiplier", bitsize, signedness: "Unsigned", orientation },
            { type: "Divider", bitsize, signedness: "Unsigned", orientation },
            { type: "Negator", bitsize, orientation },
            { type: "Comparator", bitsize, signedness: "Unsigned", orientation },
            { type: "Shifter", bitsize, shift_type: "LogicalLeft", orientation },
            { type: "BitExtender", in_bitsize: 1, out_bitsize: 1, ext_type: "Zero", orientation },
        ],
    },
    {
        category: "Misc",
        items: [{ type: "Text", alignment: "Center" }],
    },
];

export function getBitsize(props: ComponentProps) {
    if (props.type === "Constant") return props.value.length;
    return "bitsize" in props ? props.bitsize : undefined;
}
export function withBitsize(props: ComponentProps, bitsize: number): ComponentProps {
    if (props.type === "Constant") {
        return { ...props, value: props.value.padStart(bitsize, "0").slice(-bitsize) };
    }
    if (props.type === "Splitter") {
        const outputs = countOutputs(props.bit_outputs);
        const bit_outputs = splitEvenly(bitsize, outputs === props.bitsize ? bitsize : outputs);
        return { ...props, bitsize, bit_outputs };
    }
    return "bitsize" in props ? { ...props, bitsize } : props;
}
