/** Pixels per grid unit at 100% zoom. */
export const GRID_SIZE = 10;
/** How big ports and junctions are in pixels. */
export const DOT_RADIUS = 3;
/** How big bubbles are in grid units. */
export const BUBBLE_SIZE = 0.75;
/** Height of each line of a text component in grid units. */
export const LINE_HEIGHT = 1.5;
/** How far labels are from their components in pixels. */
export const LABEL_GAP = 4;
/** Pixels the pointer has to move before considering something a drag. */
export const DRAG_THRESHOLD = 4;

export const MIN_ZOOM = -5;
export const MAX_ZOOM = 10;
/** Zooming to fit stops here so that small circuits don't become huge. */
export const MAX_FIT_ZOOM = 4;
/** Space left around a circuit when zooming to fit in pixels. */
export const FIT_MARGIN = 32;
