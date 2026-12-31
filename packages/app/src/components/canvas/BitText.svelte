<script lang="ts">
    import { GRID_SIZE } from "@/lib/consts";

    let { value, width }: { value: string; width: number } = $props();

    const bitWidth = $derived(value.length > 1 ? 1 : 2);
    const perRow = $derived(width / bitWidth);
</script>

{#each value as bit, i (i)}
    <text
        x={((i % perRow) + 0.5) * bitWidth * GRID_SIZE}
        y={(Math.floor(i / perRow) * 2 + 1) * GRID_SIZE}
        text-anchor="middle"
        class="pointer-events-none translate-y-[0.5cap] fill-black font-mono text-base select-none"
    >
        {bit}
    </text>
{/each}
