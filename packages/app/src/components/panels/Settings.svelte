<script lang="ts">
    import { Settings } from "@lucide/svelte";
    import { editor } from "@/lib/editor.svelte";
    import { interfaceScales, settings, themes, type Theme } from "@/lib/settings.svelte";
    import { flyAndScale } from "@/lib/transitions";
    import Segmented from "../fields/Segmented.svelte";

    const id = $props.id();
    let open = $state(false);
    const themeOptions = Object.entries(themes) as [Theme, string][];
    const scaleOptions = interfaceScales.map((value) => ({ label: `${value}%`, value }));
</script>

<button
    type="button"
    popovertarget={id}
    aria-label="Settings"
    title="Settings"
    class="cursor-pointer text-foreground-muted transition-colors hover:text-foreground"
>
    <Settings size={16} />
</button>

<!-- The canvas shouldn't get keys that are pressed in here, such as Escape. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
    {id}
    popover
    tabindex="-1"
    class="fixed inset-auto bottom-8 left-2 z-50 block overflow-visible bg-transparent text-foreground outline-none"
    onbeforetoggle={(e) => (open = e.newState === "open")}
    ontoggle={(e) => e.newState === "open" && e.currentTarget.focus()}
    onkeydown={(e) => e.stopPropagation()}
>
    {#if open}
        <div
            class="w-64 origin-bottom-left space-y-4 border bg-panel-dark p-4 text-xs"
            transition:flyAndScale={{ y: 8 }}
        >
            <fieldset>
                <legend class="font-medium">Theme</legend>
                {#each themeOptions as [theme, name] (theme)}
                    <label
                        class={[
                            "mt-1 block cursor-pointer border p-1 transition-colors focus-within:outline",
                            theme === settings.theme
                                ? "border-primary bg-primary/10"
                                : "bg-panel-light hover:border-primary",
                        ]}
                    >
                        {name}
                        <input
                            type="radio"
                            name="theme"
                            value={theme}
                            bind:group={settings.theme}
                            class="sr-only"
                        />
                    </label>
                {/each}
            </fieldset>

            <Segmented
                label="Interface Scale"
                options={scaleOptions}
                value={settings.interfaceScale}
                columns={3}
                onselect={(scale) =>
                    settings.setInterfaceScale(scale).catch((e) => editor.showError(e))
                }
            />
        </div>
    {/if}
</div>
