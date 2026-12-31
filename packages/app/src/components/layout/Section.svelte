<script lang="ts" module>
    import { SvelteSet } from "svelte/reactivity";

    // save whether sections are closed
    const closed = new SvelteSet<string>();
</script>

<script lang="ts">
    import { ChevronDown } from "@lucide/svelte";
    import type { Snippet } from "svelte";
    import { slide } from "svelte/transition";

    let {
        id,
        title,
        children,
    }: {
        id: string;
        title: string;
        children: Snippet;
    } = $props();

    const open = $derived(!closed.has(id));
</script>

<section>
    <h2>
        <button
            type="button"
            aria-expanded={open}
            class="flex w-full cursor-pointer items-center gap-2 border-b bg-panel-light px-4 py-2 text-left text-sm font-medium -outline-offset-1"
            onclick={() => (open ? closed.add(id) : closed.delete(id))}
        >
            <span class="truncate">{title}</span>
            <ChevronDown
                size={16}
                class={["ml-auto shrink-0 transition-transform", !open && "-rotate-90"]}
            />
        </button>
    </h2>
    {#if open}
        <div class="border-b" transition:slide={{ duration: 150 }}>{@render children()}</div>
    {/if}
</section>
