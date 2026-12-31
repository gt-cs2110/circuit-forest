<script lang="ts">
    import Combobox from "./Combobox.svelte";
    import LiveTextarea from "./LiveTextarea.svelte";

    let {
        label,
        value,
        mono = false,
        multiline = false,
        stacked = multiline,
        options,
        oncommit,
    }: {
        label: string;
        /** undefined if the selection has different values */
        value: string | undefined;
        mono?: boolean;
        /** Multiline fields commit on every edit since Enter adds a line. */
        multiline?: boolean;
        /** Puts the label above the field instead of next to it. */
        stacked?: boolean;
        /** Suggested values. */
        options?: string[];
        /** The field is read-only without this. */
        oncommit?: (value: string) => void;
    } = $props();

    const placeholder = $derived(value === undefined ? "Mixed" : undefined);
    const style = $derived([
        "block border px-1 py-1 placeholder:text-foreground-muted",
        stacked ? "mt-1 w-full" : "w-3/5 shrink-0",
        oncommit && "bg-panel-light",
        mono && "font-mono",
    ]);
</script>

<label class={stacked ? "block" : "flex items-center justify-between gap-2"}>
    <span>{label}</span>
    {#if multiline}
        <LiveTextarea
            rows={4}
            value={value ?? ""}
            {placeholder}
            class={style}
            readonly={!oncommit}
            oncommit={(value) => oncommit?.(value)}
        />
    {:else if options}
        <Combobox
            aria-label={label}
            value={value ?? ""}
            {options}
            {placeholder}
            class={style}
            readonly={!oncommit}
            oncommit={(value) => oncommit?.(value)}
        />
    {:else}
        <input
            type="text"
            value={value ?? ""}
            {placeholder}
            class={style}
            readonly={!oncommit}
            onchange={(e) => {
                oncommit?.(e.currentTarget.value.trim());
                e.currentTarget.value = value ?? "";
            }}
            onkeydown={(e) => {
                if (e.key === "Enter") e.currentTarget.blur();
            }}
        />
    {/if}
</label>
