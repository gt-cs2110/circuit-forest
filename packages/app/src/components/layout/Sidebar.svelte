<script lang="ts">
    import type { Snippet } from "svelte";
    import { settings, type Side } from "@/lib/settings.svelte";

    let {
        side,
        label,
        min,
        max = 384,
        children,
    }: {
        side: Side;
        label: string;
        min: number;
        max?: number;
        children: Snippet;
    } = $props();

    const clamp = (width: number) => Math.min(Math.max(width, min), max);
    const width = $derived(clamp(settings.sidebarWidths[side]));
    let drag = $state.raw<{ x: number; width: number } | null>(null);

    const direction = $derived(side === "left" ? 1 : -1);

    const resize = (width: number) => settings.setSidebarWidth(side, clamp(width));
    function handleKeyDown(e: KeyboardEvent) {
        if (e.key === "ArrowRight") resize(width + 16 * direction);
        else if (e.key === "ArrowLeft") resize(width - 16 * direction);
        else return;
        e.preventDefault();
        e.stopPropagation();
    }
</script>

<aside
    aria-label={label}
    class={[
        "relative flex shrink-0 flex-col bg-panel-dark",
        side === "left" ? "border-r" : "border-l",
    ]}
    style:width="{width}px"
>
    {@render children()}

    <!-- This is wider than the border so that it's easier to grab. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
        role="separator"
        aria-label="Resize {label}"
        aria-orientation="vertical"
        aria-valuenow={width}
        aria-valuemin={min}
        aria-valuemax={max}
        tabindex="0"
        class={[
            "group absolute inset-y-0 z-10 flex w-2 cursor-col-resize touch-none justify-center outline-none",
            side === "left" ? "right-[-4.5px]" : "left-[-4.5px]",
        ]}
        onmousedown={(e) => e.preventDefault()}
        onpointerdown={(e) => {
            if (e.button !== 0) return;
            e.currentTarget.setPointerCapture(e.pointerId);
            drag = { x: e.clientX, width };
        }}
        onpointermove={(e) => drag && resize(drag.width + (e.clientX - drag.x) * direction)}
        onpointerup={() => (drag = null)}
        onpointercancel={() => (drag = null)}
        onkeydown={handleKeyDown}
    >
        <div
            class={[
                "w-px group-hover:bg-foreground-muted group-focus-visible:bg-primary",
                drag && "bg-foreground-muted",
            ]}
        ></div>
    </div>
</aside>
