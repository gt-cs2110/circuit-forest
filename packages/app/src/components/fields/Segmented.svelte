<script lang="ts" generics="T">
    let {
        label,
        options,
        value,
        columns = options.length,
        stacked = false,
        onselect,
    }: {
        label: string;
        options: readonly { label: string; name?: string; value: T }[];
        /** undefined if the selection has different values */
        value: T | undefined;
        columns?: number;
        /** Puts the label above the options instead of next to them. */
        stacked?: boolean;
        onselect: (value: T) => void;
    } = $props();
</script>

<div
    role="group"
    aria-label={label}
    class={[!stacked && "flex items-center justify-between gap-2"]}
>
    <span>{label}</span>
    <div
        class={["isolate grid border bg-panel-light", stacked ? "mt-1" : "w-3/5 shrink-0"]}
        style:grid-template-columns="repeat({columns}, 1fr)"
    >
        {#each options as option (option.value)}
            <button
                type="button"
                aria-label={option.name}
                title={option.name}
                aria-pressed={value === option.value}
                class={[
                    "relative -m-px cursor-pointer border bg-clip-padding py-1",
                    value === option.value
                        ? "z-10 border-primary bg-primary/10"
                        : "border-transparent hover:bg-panel-dark",
                ]}
                onclick={() => onselect(option.value)}
            >
                {option.label}
            </button>
        {/each}
    </div>
</div>
