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

    const name = $props.id();
    let radios = $state.raw<HTMLInputElement[]>([]);

    function select(option: T) {
        onselect(option);
        // The browser already checked the new option, but the value stays the same if this failed.
        options.forEach((o, i) => (radios[i].checked = o.value === value));
    }
</script>

<div
    role="radiogroup"
    aria-label={label}
    class={[!stacked && "flex items-center justify-between gap-2"]}
>
    <span>{label}</span>
    <div
        class={["isolate grid gap-px border bg-panel-light", stacked ? "mt-1" : "w-3/5 shrink-0"]}
        style:grid-template-columns="repeat({columns}, 1fr)"
    >
        {#each options as option, i (option.value)}
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
            <label
                title={option.name}
                onclick={(e) => {
                    // Only the keyboard focuses options, so arrow keys go to the canvas after a click
                    if (e.target instanceof HTMLInputElement) return;
                    e.preventDefault();
                    if (option.value !== value) onselect(option.value);
                }}
                class={[
                    "relative -m-px cursor-pointer border bg-clip-padding text-center has-focus:z-50 has-focus:outline",
                    columns < options.length ? "py-1.5" : "py-1",
                    value === option.value
                        ? "z-10 border-primary bg-primary/10"
                        : "border-transparent hover:bg-panel-dark",
                ]}
            >
                <input
                    bind:this={radios[i]}
                    type="radio"
                    {name}
                    aria-label={option.name}
                    checked={value === option.value}
                    class="sr-only"
                    onchange={() => select(option.value)}
                />
                {option.label}
            </label>
        {/each}
    </div>
</div>
