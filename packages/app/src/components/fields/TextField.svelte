<script lang="ts">
    import LiveTextarea from "./LiveTextarea.svelte";

    let {
        label,
        value,
        mono = false,
        multiline = false,
        oncommit,
    }: {
        label: string;
        /** undefined if the selection has different values */
        value: string | undefined;
        mono?: boolean;
        /** Multiline fields commit on every edit since Enter adds a line. */
        multiline?: boolean;
        oncommit: (value: string) => void;
    } = $props();

    const placeholder = $derived(value === undefined ? "Mixed" : undefined);
    const style = $derived([
        "mt-1 block w-full border bg-panel-light px-1 py-1 placeholder:text-foreground-muted",
        mono && "font-mono",
    ]);
</script>

<label class="block">
    <span class="font-medium">{label}</span>
    {#if multiline}
        <LiveTextarea rows={4} value={value ?? ""} {placeholder} class={style} {oncommit} />
    {:else}
        <input
            type="text"
            value={value ?? ""}
            {placeholder}
            class={style}
            onchange={(e) => {
                oncommit(e.currentTarget.value.trim());
                e.currentTarget.value = value ?? "";
            }}
            onkeydown={(e) => {
                if (e.key === "Enter") e.currentTarget.blur();
            }}
        />
    {/if}
</label>
