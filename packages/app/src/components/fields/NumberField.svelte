<script lang="ts">
    import { Minus, Plus } from "@lucide/svelte";

    let {
        label,
        value,
        min,
        max,
        oncommit,
    }: {
        label: string;
        /** undefined if the selection has different values */
        value: number | undefined;
        min: number;
        max: number;
        oncommit: (value: number) => void;
    } = $props();

    const id = $props.id();
    let input: HTMLInputElement;

    function commit(step = 0) {
        const text = input.value.trim();
        if (/^\d+$/.test(text)) {
            const next = Math.min(Math.max(Number(text) + step, min), max);
            if (next !== value) oncommit(next);
        }
        input.value = value?.toString() ?? "";
    }

    function handleKeyDown(e: KeyboardEvent) {
        if (e.key === "Enter") input.blur();
        else if (e.key === "ArrowUp") commit(1);
        else if (e.key === "ArrowDown") commit(-1);
        else return;
        e.preventDefault();
    }
</script>

{#snippet stepper(name: string, step: number, Icon: typeof Plus, limit: number)}
    <button
        type="button"
        tabindex="-1"
        aria-label="{name} {label}"
        disabled={value === undefined || value === limit}
        class="grid w-6 cursor-pointer place-items-center hover:bg-panel-dark disabled:cursor-default disabled:opacity-30"
        onclick={() => commit(step)}
    >
        <Icon size={12} />
    </button>
{/snippet}

<div class="flex items-center justify-between">
    <label for={id} class="font-medium">{label}</label>
    <div class="flex overflow-hidden rounded border bg-panel-light">
        {@render stepper("Decrease", -1, Minus, min)}
        <input
            bind:this={input}
            {id}
            type="text"
            inputmode="numeric"
            role="spinbutton"
            aria-valuenow={value}
            aria-valuemin={min}
            aria-valuemax={max}
            autocomplete="off"
            value={value ?? ""}
            placeholder="Mixed"
            class="w-12 border-x px-1 py-1 text-center tabular-nums placeholder:text-foreground-muted"
            onfocus={() => input.select()}
            onchange={() => commit()}
            onkeydown={handleKeyDown}
        />
        {@render stepper("Increase", 1, Plus, max)}
    </div>
</div>
