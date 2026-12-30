import type { Point } from "circuitsim-wasm";
import { MAX_ZOOM, MIN_ZOOM } from "./consts";
import { editor } from "./editor.svelte";

export const zoomScale = (level: number) => 1.2 ** level;

export function zoomTo(level: number, anchor: Point = { x: 0, y: 0 }) {
    const { viewport } = editor;
    const newLevel = Math.min(Math.max(level, MIN_ZOOM), MAX_ZOOM);
    const ratio = zoomScale(newLevel) / zoomScale(editor.zoomLevel);

    editor.zoomLevel = newLevel;
    viewport.offset = {
        x: anchor.x - (anchor.x - viewport.offset.x) * ratio,
        y: anchor.y - (anchor.y - viewport.offset.y) * ratio,
    };
}
export function zoomBy(delta: number, anchor?: Point) {
    zoomTo(editor.zoomLevel + delta, anchor);
}
