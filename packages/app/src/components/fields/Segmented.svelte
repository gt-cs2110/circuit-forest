<script lang="ts" generics="T">
    let {
        label,
        options,
        value,
        columns = options.length,
        onselect,
    }: {
        label: string;
        options: readonly { label: string; name?: string; value: T }[];
        /** undefined if the selection has different values */
        value: T | undefined;
        columns?: number;
        onselect: (value: T) => void;
    } = $props();
</script>

<div role="group" aria-label={label}>
    <span class="font-medium">{label}</span>
    <div
        class="mt-1 grid overflow-hidden rounded border"
        style:grid-template-columns="repeat({columns}, minmax(0, 1fr))"
    >
        {#each options as option (option.value)}
            <button
                type="button"
                aria-label={option.name}
                title={option.name}
                aria-pressed={value === option.value}
                class={[
                    "cursor-pointer py-2 transition-colors",
                    value === option.value
                        ? "bg-primary text-primary-foreground"
                        : "bg-panel-light hover:bg-panel-dark",
                ]}
                onclick={() => onselect(option.value)}
            >
                {option.label}
            </button>
        {/each}
    </div>
</div>
