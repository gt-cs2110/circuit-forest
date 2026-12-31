import type {
    Bounds,
    CircuitView,
    ComponentProps,
    ComponentView,
    Issue,
    Point,
    PortView,
    WireView,
} from "circuitsim-wasm";
import { add, keepOnCanvas, sub } from "./geometry";

type Signal = Pick<PortView | WireView, "value" | "issue">;

export function signalColor({ value, issue }: Signal) {
    if (issue === "MismatchedBitsizes") return "var(--color-wire-mismatch)";
    if (issue) return "var(--color-wire-error)";
    if (value.includes("X")) return "var(--color-wire-error)";
    if (value.includes("1")) return "var(--color-wire-high)";
    if (value.includes("0")) return "var(--color-wire-low)";
    return "var(--color-wire-floating)";
}

export function typeName(props: ComponentProps) {
    switch (props.type) {
        case "Gate":
            return props.kind.toUpperCase();
        case "Not":
            return "NOT";
        case "TriState":
            return "Buffer";
        default:
            return props.type;
    }
}

export const issueNames: Record<Issue, string> = {
    MismatchedBitsizes: "Mismatched bitsizes",
    ShortCircuit: "Short circuit",
    Oscillation: "Oscillation",
};

/** Every kind of issue in a circuit. */
export function findIssues({ components, wires }: CircuitView) {
    const signals: Signal[] = [...wires, ...components.flatMap((c) => c.ports)];
    return new Set(signals.flatMap((s) => s.issue ?? []));
}

/** Values longer than this are left out of the label of a short circuit. */
const MAX_LABEL_BITS = 4;

/** Labels for the ports which cause an issue. Ports at the same point share a label. */
export function issueLabels({ components }: CircuitView) {
    const points = new Map<string, { position: Point; issue: Issue; texts: Set<string> }>();
    function add({ position, issue }: PortView, text: string) {
        if (!issue) return;
        const key = `${position.x},${position.y}`;
        const point = points.get(key) ?? { position, issue, texts: new Set() };
        point.texts.add(text);
        points.set(key, point);
    }

    for (const port of components.flatMap((c) => c.ports)) {
        if (port.issue === "MismatchedBitsizes") {
            if (port.bitsize !== undefined) add(port, `${port.bitsize}-bit`);
        } else if (port.issue === "ShortCircuit" && port.driven) {
            const fits = port.driven.length <= MAX_LABEL_BITS;
            add(port, fits ? port.driven : issueNames.ShortCircuit);
        }
    }
    return [...points.values()].map(({ position, issue, texts }) => ({
        position,
        issue,
        text: [...texts].join(" ≠ "),
    }));
}

/** The bits of a component which can be toggled on the canvas. */
export function toggleableBits({ spec: { props } }: ComponentView) {
    return props.type === "Constant" ? props.value : "";
}

/** Where each bit of a value is displayed in a component, in grid units. */
export function bitCells(count: number, componentWidth: number) {
    const width = count > 1 ? 1 : 2;
    const perRow = componentWidth / width;
    return Array.from({ length: count }, (_, i) => ({
        x: (i % perRow) * width,
        y: Math.floor(i / perRow) * 2,
        width,
        height: 2,
    }));
}

/**
 * The bounds a component is displayed with.
 *
 * Probes take up the same space in the backend for any value, so this fits them to their value.
 */
export function displayBounds({ spec, bounds, ports }: ComponentView): Bounds {
    if (spec.props.type !== "Probe") return bounds;

    const [{ position, value }] = ports;
    const width = Math.min(Math.max(value.length, 2), 8);
    const height = Math.max(Math.ceil(value.length / 8), 1) * 2;
    const port = {
        North: { x: Math.floor(width / 2), y: 0 },
        East: { x: width, y: height / 2 },
        South: { x: Math.floor(width / 2), y: height },
        West: { x: 0, y: height / 2 },
    }[spec.props.orientation];
    const min = keepOnCanvas(sub(position, port), { x: 0, y: 0 });
    return { min, max: add(min, { x: width, y: height }) };
}

/** Whether a component displays its label as its content instead of next to it. */
export function isLabelInside(props: ComponentProps) {
    return props.type === "Tunnel" || props.type === "Text";
}

/** Points where 3 or more wires or ports meet. */
export function junctions({ components, wires }: CircuitView) {
    const points = new Map<string, { position: Point; signal: Signal; count: number }>();
    function add(position: Point, signal: Signal) {
        const key = `${position.x},${position.y}`;
        const point = points.get(key);
        if (point) point.count++;
        else points.set(key, { position, signal, count: 1 });
    }

    for (const wire of wires) {
        add(wire.segment.start, wire);
        add(wire.segment.end, wire);
    }
    for (const port of components.flatMap((c) => c.ports)) {
        add(port.position, port);
    }
    return [...points.values()].filter((p) => p.count >= 3);
}
