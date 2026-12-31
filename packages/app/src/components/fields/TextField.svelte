<script lang="ts">
    let {
        label,
        value,
        mono = false,
        oncommit,
    }: {
        label: string;
        /** undefined if the selection has different values */
        value: string | undefined;
        mono?: boolean;
        oncommit: (value: string) => void;
    } = $props();
</script>

<label class="block">
    <span class="font-medium">{label}</span>
    <input
        type="text"
        value={value ?? ""}
        placeholder={value === undefined ? "Mixed" : undefined}
        class={[
            "mt-1 block w-full border bg-panel-light px-1 py-1 placeholder:text-foreground-muted",
            mono && "font-mono",
        ]}
        onchange={(e) => {
            oncommit(e.currentTarget.value.trim());
            e.currentTarget.value = value ?? "";
        }}
        onkeydown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
        }}
    />
</label>
