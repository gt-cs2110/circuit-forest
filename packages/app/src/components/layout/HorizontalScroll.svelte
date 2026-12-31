<script lang="ts">
    import type { Snippet } from "svelte";

    let { children }: { children: Snippet } = $props();

    const MIN_THUMB_WIDTH = 32;

    let viewport: HTMLDivElement;
    let viewportWidth = $state(0);
    let contentWidth = $state(0);
    let scrollLeft = $state(0);
    let scrolling = $state(false);
    let timeout: ReturnType<typeof setTimeout> | undefined;
    let drag = $state.raw<{ x: number; scrollLeft: number } | null>(null);

    const maxScroll = $derived(contentWidth - viewportWidth);
    const thumbWidth = $derived(
        Math.max((viewportWidth / contentWidth) * viewportWidth, MIN_THUMB_WIDTH),
    );
    const maxThumbLeft = $derived(viewportWidth - thumbWidth);

    function handleWheel(e: WheelEvent) {
        if (maxScroll <= 0 || Math.abs(e.deltaX) >= Math.abs(e.deltaY)) return;
        e.preventDefault();
        viewport.scrollLeft += e.deltaY;
    }
    function handleScroll() {
        scrollLeft = viewport.scrollLeft;
        scrolling = true;
        clearTimeout(timeout);
        timeout = setTimeout(() => (scrolling = false), 700);
    }

    function handlePointerDown(e: PointerEvent & { currentTarget: HTMLElement }) {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);

        // Pressing outside of the thumb moves it to the pointer
        if (e.target === e.currentTarget) {
            const x = e.clientX - e.currentTarget.getBoundingClientRect().left;
            viewport.scrollLeft = ((x - thumbWidth / 2) / maxThumbLeft) * maxScroll;
        }
        drag = { x: e.clientX, scrollLeft: viewport.scrollLeft };
    }
    function handlePointerMove(e: PointerEvent) {
        if (!drag) return;
        viewport.scrollLeft = drag.scrollLeft + ((e.clientX - drag.x) / maxThumbLeft) * maxScroll;
    }
</script>

<div class="group/scroll relative h-full min-w-0">
    <div
        bind:this={viewport}
        bind:clientWidth={viewportWidth}
        class="h-full overflow-x-auto overflow-y-hidden"
        onwheel={handleWheel}
        onscroll={handleScroll}
    >
        <div bind:offsetWidth={contentWidth} class="flex h-full w-max">{@render children()}</div>
    </div>

    {#if maxScroll > 0}
        <div
            aria-hidden="true"
            class="group/bar absolute inset-x-0 bottom-0 h-1 touch-none"
            onpointerdown={handlePointerDown}
            onpointermove={handlePointerMove}
            onpointerup={() => (drag = null)}
            onpointercancel={() => (drag = null)}
        >
            <div
                class={[
                    "h-full bg-foreground transition-opacity",
                    drag
                        ? "opacity-50"
                        : scrolling
                          ? "opacity-25"
                          : "opacity-0 group-hover/bar:opacity-35 group-hover/scroll:opacity-25",
                ]}
                style:width="{thumbWidth}px"
                style:translate="{(scrollLeft / maxScroll) * maxThumbLeft}px"
            ></div>
        </div>
    {/if}
</div>
