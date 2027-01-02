<script lang="ts">
    import type { Splitter } from "circuitsim-wasm";
    import { toggleCut } from "@/lib/splitter";

    let {
        bitsize,
        value,
        oncommit,
    }: {
        bitsize: number;
        value: Splitter["bit_outputs"];
        oncommit: (value: Splitter["bit_outputs"]) => void;
    } = $props();

    const COLUMNS = 8;

    // Skipped bits at the end aren't included in the value
    const bitOutputs = $derived(Array.from({ length: bitsize }, (_, bit) => value[bit]));
    const bits = $derived(Array.from({ length: bitsize }, (_, i) => bitsize - 1 - i));
    const columns = $derived(Math.min(bitsize, COLUMNS));

    /** Whether a bit is in a different group than the one above it. */
    const isCut = (bit: number) => bitOutputs[bit] !== bitOutputs[bit + 1];
    /** Whether there's anything to split or join between a bit and the one above it. */
    const canToggle = (bit: number) =>
        bit >= 0 &&
        bit < bitsize - 1 &&
        (bitOutputs[bit] !== undefined || bitOutputs[bit + 1] !== undefined);
</script>

<!-- The text field can be used with a keyboard -->
{#snippet cut(bit: number, position: string)}
    {#if canToggle(bit)}
        <button
            type="button"
            tabindex="-1"
            aria-label="{isCut(bit) ? 'Join' : 'Split'} bits {bit + 1} and {bit}"
            class={["group absolute inset-y-0 z-10 flex cursor-pointer", position]}
            onclick={() => oncommit(toggleCut(bitOutputs, bit))}
        >
            <span
                class={[
                    "h-full opacity-0 group-hover:opacity-100",
                    isCut(bit) ? "w-1 bg-primary/40" : "w-0.5 bg-primary",
                ]}
            ></span>
        </button>
    {/if}
{/snippet}

<div
    role="group"
    aria-label="Groups"
    class="grid gap-y-1 font-mono text-xxs select-none"
    style:grid-template-columns="repeat({columns}, 1fr)"
>
    {#each bits as bit (bit)}
        {const skipped = $derived(bitOutputs[bit] === undefined)}
        {const start = $derived(bit === bitsize - 1 || isCut(bit))}
        {const end = $derived(bit === 0 || isCut(bit - 1))}
        {const rowStart = $derived(bit % COLUMNS === COLUMNS - 1)}
        {const rowEnd = $derived(bit % COLUMNS === 0)}

        <div class="relative h-6" style:grid-column={columns - (bit % COLUMNS)}>
            <div
                class={[
                    "absolute inset-y-0 grid place-items-center border-y",
                    // Groups fade out where they continue on another row
                    start
                        ? "left-px border-l"
                        : rowStart
                          ? "-left-2 mask-l-from-[calc(100%-0.5rem)] pl-2"
                          : "left-0",
                    end
                        ? "right-px border-r"
                        : rowEnd
                          ? "-right-2 mask-r-from-[calc(100%-0.5rem)] pr-2"
                          : "right-0",
                    skipped ? "border-dashed text-foreground-muted" : "bg-panel-light",
                ]}
            >
                {bit}
            </div>
            <!-- Each boundary covers half of the bits on both sides, even if they're on different rows -->
            {@render cut(
                bit,
                rowStart ? "left-0 w-1/2 justify-start" : "right-1/2 w-full justify-center",
            )}
            {#if rowEnd}
                {@render cut(bit - 1, "right-0 w-1/2 justify-end")}
            {/if}
        </div>
    {/each}
</div>
