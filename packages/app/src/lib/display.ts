import type { CircuitView, ComponentProps, ComponentView, Point } from "circuitsim-wasm";

export function valueColor(value: string) {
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

/** Whether a component displays its label as its content instead of next to it. */
export function isLabelInside(props: ComponentProps) {
    return props.type === "Tunnel" || props.type === "Text";
}

/** Points where 3 or more wires or ports meet. */
export function junctions({ components, wires }: CircuitView) {
    const points = new Map<string, { position: Point; value: string; count: number }>();
    function add(position: Point, value: string) {
        const key = `${position.x},${position.y}`;
        const point = points.get(key);
        if (point) point.count++;
        else points.set(key, { position, value, count: 1 });
    }

    for (const { segment, value } of wires) {
        add(segment.start, value);
        add(segment.end, value);
    }
    for (const { position, value } of components.flatMap((c) => c.ports)) {
        add(position, value);
    }
    return [...points.values()].filter((p) => p.count >= 3);
}
