<script lang="ts">
    import { GRID_SIZE } from "@/lib/consts";
    import { bitCells } from "@/lib/display";

    let {
        value,
        width,
        color = "var(--color-black)",
    }: { value: string; width: number; color?: string } = $props();
</script>

{#each bitCells(value.length, width) as cell, i (i)}
    <text
        x={(cell.x + cell.width / 2) * GRID_SIZE}
        y={(cell.y + cell.height / 2) * GRID_SIZE}
        text-anchor="middle"
        fill={color}
        class="pointer-events-none translate-y-[0.5cap] font-mono text-base select-none"
    >
        {value[i]}
    </text>
{/each}
