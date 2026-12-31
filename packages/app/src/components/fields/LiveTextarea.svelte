<script lang="ts">
    import type { HTMLTextareaAttributes } from "svelte/elements";

    let {
        value,
        oncommit,
        onblur,
        ...rest
    }: Omit<HTMLTextareaAttributes, "value" | "oninput"> & {
        value: string;
        oncommit: (value: string) => void;
    } = $props();

    function commit(field: HTMLTextAreaElement) {
        oncommit(field.value);
        if (field.value === value) return;

        const caret = Math.max(field.selectionEnd - (field.value.length - value.length), 0);
        field.value = value;
        field.setSelectionRange(caret, caret);
    }
    function trim() {
        let trimmed = value.trimEnd();
        trimmed = trimmed.includes("\n") ? trimmed : trimmed.trimStart();
        if (trimmed !== value) oncommit(trimmed);
    }
</script>

<textarea
    {...rest}
    {value}
    oninput={(e) => commit(e.currentTarget)}
    onblur={(e) => {
        trim();
        onblur?.(e);
    }}
></textarea>
