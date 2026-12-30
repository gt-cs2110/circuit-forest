import { cubicOut } from "svelte/easing";
import type { TransitionConfig } from "svelte/transition";

export function flyAndScale(
    node: Element,
    { x = 0, y = -8, start = 0.95, duration = 150 } = {},
): TransitionConfig {
    const { transform } = getComputedStyle(node);
    const base = transform === "none" ? "" : transform;

    return {
        duration,
        easing: cubicOut,
        css: (t, u) => `
            transform: ${base} translate3d(${x * u}px, ${y * u}px, 0) scale(${1 - (1 - start) * u});
            opacity: ${t};
        `,
    };
}
