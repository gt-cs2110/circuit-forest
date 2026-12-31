import type { Bounds, Orientation, Point, Segment } from "circuitsim-wasm";

export const add = (a: Point, b: Point): Point => ({ x: a.x + b.x, y: a.y + b.y });
export const sub = (a: Point, b: Point): Point => ({ x: a.x - b.x, y: a.y - b.y });
export const round = (p: Point): Point => ({ x: Math.round(p.x), y: Math.round(p.y) });
export const equal = (a: Point, b: Point) => a.x === b.x && a.y === b.y;

/** The top left corner of the area containing all of the points. */
export function minPoint(points: Point[]): Point {
    return {
        x: Math.min(...points.map((p) => p.x)),
        y: Math.min(...points.map((p) => p.y)),
    };
}
/** The bottom right corner of the area containing all of the points. */
export function maxPoint(points: Point[]): Point {
    return {
        x: Math.max(...points.map((p) => p.x)),
        y: Math.max(...points.map((p) => p.y)),
    };
}
export function midpoint(a: Point, b: Point): Point {
    return {
        x: (a.x + b.x) / 2,
        y: (a.y + b.y) / 2,
    };
}
/** Limits an offset so that something with the given top left corner stays on the canvas. */
export function keepOnCanvas(offset: Point, min: Point): Point {
    return { x: Math.max(offset.x, -min.x), y: Math.max(offset.y, -min.y) };
}

export function boundsOf(a: Point, b: Point): Bounds {
    return {
        min: { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y) },
        max: { x: Math.max(a.x, b.x), y: Math.max(a.y, b.y) },
    };
}
export function intersects(a: Bounds, b: Bounds) {
    return a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y;
}

/**
 * Wires have no identity in the backend besides their position, so selections refer to them by
 * their endpoints.
 */
export type WireId = `${number},${number}:${number},${number}`;
export function wireId({ start, end }: Segment): WireId {
    return `${start.x},${start.y}:${end.x},${end.y}`;
}

export const directions: Record<Orientation, Point> = {
    North: { x: 0, y: -1 },
    East: { x: 1, y: 0 },
    South: { x: 0, y: 1 },
    West: { x: -1, y: 0 },
};
export function isHorizontal(orientation: Orientation) {
    return orientation === "East" || orientation === "West";
}

/** Splits a drag into at most two wires, with `horizontalFirst` deciding which way it bends. */
export function wirePath(start: Point, end: Point, horizontalFirst: boolean): Segment[] {
    const corner = horizontalFirst ? { x: end.x, y: start.y } : { x: start.x, y: end.y };
    return [
        { start, end: corner },
        { start: corner, end },
    ].filter((s) => !equal(s.start, s.end));
}
