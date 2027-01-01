<script lang="ts">
    import { Plus, X } from "@lucide/svelte";
    import type { CircuitId, CircuitInfo } from "circuitsim-wasm";
    import { onMount, tick } from "svelte";
    import { DRAG_THRESHOLD } from "@/lib/consts";
    import { editor } from "@/lib/editor.svelte";
    import { commitFocused, isTextField } from "@/lib/focus";
    import { onMenu, showContextMenu } from "@/lib/menu";
    import HorizontalScroll from "../layout/HorizontalScroll.svelte";

    function reveal(current: boolean) {
        return (node: HTMLElement) => {
            if (current) node.scrollIntoView({ block: "nearest", inline: "nearest" });
        };
    }

    /** The tab being renamed and what has been typed so far. */
    let renaming = $state.raw<{ id: CircuitId; name: string } | null>(null);

    function startRenaming({ id, name }: CircuitInfo) {
        renaming = { id, name };
    }
    function finishRenaming(circuit: CircuitInfo) {
        const name = renaming?.name.trim();
        renaming = null;
        if (name && name !== circuit.name) editor.renameCircuit(circuit.id, name);
    }
    function handleContextMenu(e: MouseEvent, circuit: CircuitInfo) {
        // Text fields have their own menu
        if (isTextField(e.target)) return;
        e.preventDefault();
        stopDrag();
        commitFocused();
        showContextMenu([
            { text: "Rename", action: () => startRenaming(circuit) },
            { text: "Duplicate", action: () => editor.duplicateCircuit(circuit) },
            { item: "Separator" },
            {
                text: "Delete",
                enabled: editor.circuits.length > 1,
                action: () => editor.removeCircuit(circuit),
            },
        ]).catch((e) => editor.showError(e));
    }

    /** Commits text first so that it applies to the circuit it was typed in. */
    function runCircuitAction(action: () => void) {
        commitFocused();
        action();
    }
    function showAdjacent(step: number) {
        runCircuitAction(() => editor.showAdjacent(step));
    }
    /** On macOS, a focused webview takes Ctrl+Tab before the native menu can. */
    function handleKeyDown(e: KeyboardEvent) {
        if (e.key !== "Tab" || !e.ctrlKey || e.metaKey || e.altKey) return;
        e.preventDefault();
        showAdjacent(e.shiftKey ? -1 : 1);
    }
    onMount(() =>
        onMenu({
            "new-circuit": () => runCircuitAction(() => editor.addCircuit()),
            "duplicate-circuit": () =>
                runCircuitAction(() => editor.duplicateCircuit(editor.circuit)),
            "delete-circuit": () =>
                runCircuitAction(() => {
                    if (editor.circuits.length > 1) editor.removeCircuit(editor.circuit);
                }),
            "next-circuit": () => showAdjacent(1),
            "previous-circuit": () => showAdjacent(-1),
        }),
    );

    /** Where a tab was pressed, with the edges of every tab before any of them move. */
    let press: { index: number; x: number; edges: { left: number; right: number }[] } | null = null;
    /** The tab being dragged, how far it has moved in pixels, and the index it would move to. */
    let drag = $state.raw<{ from: number; to: number; delta: number; width: number } | null>(null);

    function positionInList(e: PointerEvent & { currentTarget: HTMLElement }) {
        const tab = e.currentTarget.parentElement!;
        return e.clientX - tab.parentElement!.getBoundingClientRect().left;
    }
    function handlePointerDown(
        e: PointerEvent & { currentTarget: HTMLElement },
        id: CircuitId,
        index: number,
    ) {
        // Control-clicking opens the context menu on macOS
        if (e.button !== 0 || e.ctrlKey) return;
        const list = e.currentTarget.parentElement!.parentElement!;
        const start = list.getBoundingClientRect().left;
        // tabs have fractional widths. avoid rounding with this
        const edges = [...list.children].map((tab) => {
            const { left, right } = tab.getBoundingClientRect();
            return { left: left - start, right: right - start };
        });
        e.currentTarget.setPointerCapture(e.pointerId);
        press = { index, x: positionInList(e), edges };

        commitFocused();
        editor.show(id);
    }
    async function handlePointerMove(e: PointerEvent & { currentTarget: HTMLElement }) {
        if (!press) return;
        const { index: from, x, edges } = press;
        const button = e.currentTarget;
        const moved = positionInList(e) - x;
        if (!drag && Math.abs(moved) < DRAG_THRESHOLD) return;

        const { left, right } = edges[from];
        const delta = Math.min(
            Math.max(moved, edges[0].left - left),
            edges[edges.length - 1].right - right,
        );
        const middles = edges.map((t) => (t.left + t.right) / 2);
        const before = middles.filter((m, i) => i < from && left + delta < m).length;
        const after = middles.filter((m, i) => i > from && right + delta > m).length;
        drag = { from, to: from - before + after, delta, width: right - left };

        await tick();
        button.parentElement!.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
    function handlePointerUp(id: CircuitId) {
        if (drag) editor.moveCircuit(id, drag.to);
        stopDrag();
    }
    function stopDrag() {
        press = null;
        drag = null;
    }

    /** How far a tab is from its usual place during a drag. */
    function shift(index: number) {
        if (!drag) return 0;
        const { from, to, delta, width } = drag;
        if (index === from) return delta;
        if (index > from && index <= to) return -width;
        if (index < from && index >= to) return width;
        return 0;
    }
</script>

<svelte:window onkeydown={handleKeyDown} />

<div class="flex h-9 shrink-0 border-b bg-panel-dark text-sm">
    <HorizontalScroll>
        {#each editor.circuits as circuit, i (circuit.id)}
            {const dragged = $derived(drag?.from === i)}
            {const current = $derived(circuit.id === editor.circuit.id)}
            {const draft = $derived(renaming?.id === circuit.id ? renaming.name : null)}
            <div
                {@attach reveal(current)}
                class={[
                    "group relative shrink-0 border-l font-medium first:-ml-px",
                    current
                        ? "bg-panel-light text-foreground-highlight"
                        : "bg-panel-dark text-foreground-muted hover:bg-panel-light",
                    dragged && "z-10 shadow-[1px_0_var(--color-border)]",
                    drag && !dragged && "transition-[translate]",
                ]}
                style:translate={drag ? `${shift(i)}px` : undefined}
                role="presentation"
                oncontextmenu={(e) => handleContextMenu(e, circuit)}
            >
                <button
                    type="button"
                    aria-current={current}
                    class={[
                        "h-full cursor-pointer px-6 whitespace-pre -outline-offset-1",
                        draft !== null && "invisible",
                    ]}
                    onclick={() => editor.show(circuit.id)}
                    onpointerdown={(e) => handlePointerDown(e, circuit.id, i)}
                    onpointermove={handlePointerMove}
                    onpointerup={() => handlePointerUp(circuit.id)}
                    onpointercancel={stopDrag}
                    ondblclick={() => startRenaming(circuit)}
                >
                    {draft ?? circuit.name}
                </button>
                {#if draft !== null}
                    <!-- The hidden name behind this sizes the tab -->
                    <input
                        type="text"
                        aria-label="Rename {circuit.name}"
                        value={draft}
                        spellcheck={false}
                        class="absolute inset-0 w-full px-5 text-center"
                        oninput={(e) =>
                            (renaming = { id: circuit.id, name: e.currentTarget.value })
                        }
                        onkeydown={(e) => {
                            if (e.isComposing) return;
                            if (e.key === "Escape") renaming = null;
                            else if (e.key === "Enter") e.currentTarget.blur();
                        }}
                        onblur={() => finishRenaming(circuit)}
                        {@attach (field) => {
                            field.focus();
                            field.select();
                        }}
                    />
                {/if}
                <button
                    type="button"
                    aria-label="Delete {circuit.name}"
                    title="Delete"
                    disabled={editor.circuits.length === 1}
                    class="absolute inset-y-0 right-0.5 my-auto size-4.5 cursor-pointer p-0.5 opacity-0 group-hover:opacity-50 focus-visible:opacity-50 enabled:hover:text-error disabled:invisible"
                    hidden={draft !== null}
                    onclick={() => editor.removeCircuit(circuit)}
                >
                    <X size={14} />
                </button>
            </div>
        {/each}
    </HorizontalScroll>
    <button
        type="button"
        aria-label="New circuit"
        title="New circuit"
        class="cursor-pointer border-l px-2.5 text-foreground-muted -outline-offset-1 hover:bg-panel-light"
        onclick={() => editor.addCircuit()}
    >
        <Plus size={16} />
    </button>
</div>
