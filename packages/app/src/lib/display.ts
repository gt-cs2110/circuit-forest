import type { CircuitView, ComponentProps, Point } from "circuitsim-wasm";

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
