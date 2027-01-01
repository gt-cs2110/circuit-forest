import type { Bounds, Point } from "circuitsim-wasm";
import { FIT_MARGIN, GRID_SIZE, MAX_FIT_ZOOM, MAX_ZOOM, MIN_ZOOM } from "./consts";
import { editor } from "./editor.svelte";
import { midpoint } from "./geometry";

const ZOOM_STEP = 1.2;
export const zoomScale = (level: number) => ZOOM_STEP ** level;

const canvasCenter = (): Point => ({
    x: editor.canvasSize.width / 2,
    y: editor.canvasSize.height / 2,
});

export function zoomTo(level: number, anchor = canvasCenter()) {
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
/** Area is in pixels at 100% zoom. */
export function zoomToFit({ min, max }: Bounds) {
    const { width, height } = editor.canvasSize;
    const scale = Math.min(
        (width - 2 * FIT_MARGIN) / (max.x - min.x),
        (height - 2 * FIT_MARGIN) / (max.y - min.y),
    );
    // The canvas can be smaller than the margins
    const level = scale > 0 ? Math.log(scale) / Math.log(ZOOM_STEP) : MIN_ZOOM;
    zoomTo(Math.min(level, MAX_FIT_ZOOM));

    const center = midpoint(min, max);
    const newScale = zoomScale(editor.zoomLevel);
    editor.viewport.offset = {
        x: width / 2 - (center.x + GRID_SIZE / 2) * newScale,
        y: height / 2 - (center.y + GRID_SIZE / 2) * newScale,
    };
}
