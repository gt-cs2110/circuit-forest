<script lang="ts">
    import { getCurrentWindow } from "@tauri-apps/api/window";
    import { onMount } from "svelte";
    import { editor } from "@/lib/editor.svelte";
    import { isTextField } from "@/lib/focus";
    import { setMenuEnabled } from "@/lib/menu";

    /** Whether a text field is focused, since some items also work on text. */
    let typing = $state(false);

    // This only changes when needed, unlike the component itself which changes on every edit
    const canEditLabel = $derived(editor.editable !== undefined);

    function update() {
        setMenuEnabled({
            undo: editor.canUndo || typing,
            redo: editor.canRedo || typing,
            duplicate: editor.canEditSelection,
            delete: editor.canEditSelection || typing,
            "select-all": editor.canSelectAll || typing,
            "edit-label": canEditLabel,
            flip: editor.canFlip,
            orient: editor.canOrient,
            nudge: editor.canEditSelection,
            "delete-circuit": editor.hasMultipleCircuits,
            "next-circuit": editor.hasMultipleCircuits,
            "previous-circuit": editor.hasMultipleCircuits,
            "zoom-fit": !editor.isEmpty,
        }).catch((e) => editor.showError(e));
    }
    $effect(update);
    // Another window could have changed the menu
    onMount(() => {
        const unlisten = getCurrentWindow().onFocusChanged((e) => e.payload && update());
        return () => void unlisten.then((f) => f());
    });
</script>

<svelte:window
    onfocusin={(e) => (typing = isTextField(e.target))}
    onfocusout={() => (typing = false)}
/>
