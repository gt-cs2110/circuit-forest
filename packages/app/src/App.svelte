<script lang="ts">
    import { getCurrentWindow } from "@tauri-apps/api/window";
    import { onMount } from "svelte";
    import Canvas from "./components/canvas/Canvas.svelte";
    import MenuState from "./components/MenuState.svelte";
    import Sidebar from "./components/layout/Sidebar.svelte";
    import Palette from "./components/panels/Palette.svelte";
    import Properties from "./components/panels/Properties.svelte";
    import StatusBar from "./components/panels/StatusBar.svelte";
    import Tabs from "./components/panels/Tabs.svelte";
    import { editor } from "./lib/editor.svelte";
    import { commitFocused, isTextField } from "./lib/focus";
    import { onMenu } from "./lib/menu";
    import { flyAndScale } from "./lib/transitions";

    function runFileAction(action: () => void) {
        commitFocused();
        action();
    }
    onMount(() =>
        onMenu({
            open: () => runFileAction(() => editor.open()),
            save: () => runFileAction(() => editor.save()),
            "save-as": () => runFileAction(() => editor.save(true)),
        }),
    );
    $effect(() => {
        getCurrentWindow()
            .setTitle(`${editor.dirty ? "• " : ""}${editor.fileName} - CircuitSim`)
            .catch((e) => editor.showError(e));
    });
    onMount(() => {
        const unlisten = getCurrentWindow().onCloseRequested(async (e) => {
            commitFocused();
            if (!(await editor.confirmLeave())) e.preventDefault();
        });
        return () => void unlisten.then((f) => f());
    });
</script>

<svelte:window
    onfocusout={() => editor.commit()}
    oncontextmenu={(e) => {
        if (!isTextField(e.target)) e.preventDefault();
    }}
/>

<MenuState />

<div class="flex h-screen flex-col">
    <div class="flex min-h-0 flex-1">
        <Sidebar side="left" label="Components" min={192}><Palette /></Sidebar>
        <main class="flex min-w-0 flex-1 flex-col">
            <Tabs />
            {#key editor.circuit.id}<Canvas />{/key}
        </main>
        <Sidebar side="right" label="Properties" min={240}><Properties /></Sidebar>
    </div>

    <StatusBar />
</div>

{#if editor.error}
    {#key editor.error}
        <div
            role="alert"
            class="fixed top-12 left-1/2 -translate-x-1/2 border border-error-border bg-error px-4 py-2 text-sm text-error-foreground"
            transition:flyAndScale
        >
            {editor.error}
        </div>
    {/key}
{/if}
