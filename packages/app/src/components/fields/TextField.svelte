<script lang="ts">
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
        multiline?: boolean;
        oncommit: (value: string) => void;
    } = $props();

    const placeholder = $derived(value === undefined ? "Mixed" : undefined);
    const style = $derived([
        "mt-1 block w-full border bg-panel-light px-1 py-1 placeholder:text-foreground-muted",
        mono && "font-mono",
    ]);

    function commit(field: HTMLInputElement | HTMLTextAreaElement) {
        oncommit(
            multiline && field.value.includes("\n") ? field.value.trimEnd() : field.value.trim(),
        );
        field.value = value ?? "";
    }
</script>

<label class="block">
    <span class="font-medium">{label}</span>
    {#if multiline}
        <textarea
            rows="4"
            value={value ?? ""}
            {placeholder}
            class={style}
            onchange={(e) => commit(e.currentTarget)}
        ></textarea>
    {:else}
        <input
            type="text"
            value={value ?? ""}
            {placeholder}
            class={style}
            onchange={(e) => commit(e.currentTarget)}
            onkeydown={(e) => {
                if (e.key === "Enter") e.currentTarget.blur();
            }}
        />
    {/if}
</label>
