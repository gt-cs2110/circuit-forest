<script lang="ts">
    import { componentShape } from "circuitsim-wasm";
    import { onMount } from "svelte";
    import { DOT_RADIUS, GRID_SIZE } from "@/lib/consts";
    import { typeName } from "@/lib/display";
    import { editor } from "@/lib/editor.svelte";
    import { isTextField } from "@/lib/focus";
    import { onMenu } from "@/lib/menu";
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
    const results = $derived.by(() => {
        const index = (item: { name: string }) => item.name.toLowerCase().indexOf(query);
        const matches = categories.flatMap((c) => c.items).filter((i) => index(i) >= 0);
        return [...matches.filter((i) => index(i) === 0), ...matches.filter((i) => index(i) > 0)];
    });

    let input: HTMLInputElement;
    let list: HTMLElement;
    let focused = $state(false);
    /** What enter would place. */
    const match = $derived(focused && query ? results[0] : undefined);

    function startSearch() {
        input.focus();
        input.select();
    }
    onMount(() => onMenu({ search: startSearch }));
    function handleWindowKeyDown(e: KeyboardEvent) {
        if (e.key !== "/" || e.metaKey || e.ctrlKey || e.altKey || isTextField(e.target)) return;
        e.preventDefault();
        startSearch();
    }
    function finishSearch() {
        search = "";
        // Gives the keyboard back to the canvas
        input.blur();
    }
    function handleKeyDown(e: KeyboardEvent) {
        if (e.isComposing) return;
        if (e.key === "Escape") {
            e.preventDefault();
            finishSearch();
        } else if (e.key === "Enter" && match) {
            e.preventDefault();
            if (!editor.isPlacing(match.props)) editor.togglePlacing(match.props);
            finishSearch();
        }
    }
</script>

<svelte:window onkeydown={handleWindowKeyDown} />

<input
    bind:this={input}
    bind:value={search}
    type="search"
    aria-label="Search components"
    placeholder="Search..."
    class="h-9 w-full shrink-0 appearance-none border-b bg-panel-light px-4 text-sm text-foreground-highlight placeholder:text-foreground-muted"
    onfocus={() => (focused = true)}
    onblur={() => (focused = false)}
    oninput={() => (list.scrollTop = 0)}
    onkeydown={handleKeyDown}
/>

{#snippet grid(items: typeof results)}
    <div class="grid grid-cols-fill-20 gap-2 p-2">
        {#each items as item (item.name)}
            {const {
                props,
                name,
                shape: { bounds, ports },
            } = $derived(item)}
            {const placing = $derived(editor.isPlacing(props))}
            <button
                type="button"
                aria-pressed={placing}
                class={[
                    "flex aspect-square cursor-pointer flex-col items-center border py-1 text-xs",
                    placing || item === match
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
                    <ComponentShape {props} {bounds} value="0" />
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
{/snippet}

<div bind:this={list} class="overflow-y-auto">
    {#if !query}
        {#each categories as { category, items } (category)}
            <Section id="palette/{category}" title={category}>{@render grid(items)}</Section>
        {/each}
    {:else if results.length > 0}
        {@render grid(results)}
    {:else}
        <p class="px-4 py-3 text-xs text-foreground-muted">No matches</p>
    {/if}
</div>
