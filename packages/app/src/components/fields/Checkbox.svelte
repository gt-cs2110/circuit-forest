<script lang="ts">
    import { Check } from "@lucide/svelte";

    let { label, checked = $bindable() }: { label: string; checked: boolean } = $props();
</script>

<label class="group flex cursor-pointer items-center gap-1.5">
    <span class="relative isolate grid size-3.5 place-items-center">
        <input
            type="checkbox"
            bind:checked
            class="peer absolute inset-0 cursor-pointer appearance-none border bg-panel-light group-hover:border-primary checked:border-primary checked:bg-primary"
        />
        <Check
            size={10}
            strokeWidth={4}
            class="pointer-events-none relative z-50 text-primary-foreground opacity-0 peer-checked:opacity-100"
        />
    </span>
    {label}
</label>
