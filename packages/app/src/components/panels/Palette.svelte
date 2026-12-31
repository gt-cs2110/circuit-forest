<script lang="ts">
    import { componentShape } from "circuitsim-wasm";
    import { DOT_RADIUS, GRID_SIZE } from "@/lib/consts";
    import { typeName } from "@/lib/display";
    import { editor } from "@/lib/editor.svelte";
    import { palette } from "@/lib/palette";
    import ComponentShape from "../canvas/ComponentShape.svelte";
    import Section from "../layout/Section.svelte";

    const categories = palette.map(({ category, items }) => ({
        category,
        items: items.map((props) => ({
            props,
            name: typeName(props),
            shape: componentShape(props, ""),
        })),
    }));

    let search = $state("");
    const query = $derived(search.trim().toLowerCase());
    const results = $derived(
        categories
            .map((c) => ({
                ...c,
                items: c.items.filter((i) => i.name.toLowerCase().includes(query)),
            }))
            .filter((c) => c.items.length > 0),
    );
</script>

<input
    bind:value={search}
    type="search"
    aria-label="Search components"
    placeholder="Search..."
    class="h-9 w-full shrink-0 appearance-none border-b bg-panel-light px-4 text-sm text-foreground-highlight placeholder:text-foreground-muted"
/>

<div class="overflow-y-auto">
    {#each results as { category, items } (category)}
        <Section id="palette/{category}" title={category}>
            <div class="grid grid-cols-fill-20 gap-2 p-2">
                {#each items as { props, name, shape: { bounds, ports } } (name)}
                    {const placing = $derived(editor.isPlacing(props))}
                    <button
                        type="button"
                        aria-pressed={placing}
                        class={[
                            "flex aspect-square cursor-pointer flex-col items-center border py-1 text-xs transition-colors",
                            placing
                                ? "border-primary bg-primary/10"
                                : "bg-panel-light hover:border-primary",
                        ]}
                        onclick={() => editor.togglePlacing(props)}
                    >
                        <svg
                            class="my-auto overflow-visible"
                            width={(bounds.max.x - bounds.min.x) * GRID_SIZE}
                            height={(bounds.max.y - bounds.min.y) * GRID_SIZE}
                        >
                            <ComponentShape {props} {bounds} />
                            {#each ports as port, i (i)}
                                <circle
                                    cx={(port.x - bounds.min.x) * GRID_SIZE}
                                    cy={(port.y - bounds.min.y) * GRID_SIZE}
                                    r={DOT_RADIUS}
                                    fill="var(--color-port)"
                                />
                            {/each}
                        </svg>
                        {name}
                    </button>
                {/each}
            </div>
        </Section>
    {:else}
        <p class="px-4 py-3 text-xs text-foreground-muted">No matches</p>
    {/each}
</div>
