<script lang="ts">
    import type { HTMLInputAttributes } from "svelte/elements";

    let {
        value,
        options,
        oncommit,
        style,
        oninput,
        onblur,
        ...rest
    }: Omit<HTMLInputAttributes, "value" | "style"> & {
        value: string;
        /** Suggested values, but any other value can also be entered. */
        options: string[];
        oncommit: (value: string) => void;
        style?: string;
    } = $props();

    const id = $props.id();
    let input: HTMLInputElement;
    let open = $state(false);
    /** This is empty until something is typed so that every option is shown at first. */
    let query = $state("");
    let active = $state(-1);

    const matches = $derived(
        options.filter((o) => o.toLowerCase().includes(query.trim().toLowerCase())),
    );
    const visible = $derived(
        open && matches.length > 0 && !(matches.length === 1 && matches[0] === query.trim()),
    );

    function finish(next: string) {
        input.value = next;
        input.blur();
    }
    function handleKeyDown(e: KeyboardEvent) {
        if (e.isComposing) return;
        if (e.key === "Enter") {
            if (!e.repeat) finish(visible && active >= 0 ? matches[active] : input.value);
        } else if (e.key === "Escape") {
            finish(value);
        } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            open = true;
            const step = e.key === "ArrowDown" ? 1 : -1;
            const start = active === -1 && step === -1 ? 0 : active;
            if (matches.length > 0) active = (start + step + matches.length) % matches.length;
        } else {
            return;
        }
        e.preventDefault();
    }

    /** Puts the list below the input, or above it if there isn't enough space. */
    function place(list: HTMLElement) {
        const field = input.getBoundingClientRect();
        list.style.minWidth = `${field.width}px`;
        const { width, height } = list.getBoundingClientRect();
        const below = field.bottom + 4;
        const top = below + height > window.innerHeight ? field.top - 4 - height : below;
        list.style.top = `${Math.max(top, 0)}px`;
        list.style.left = `${Math.max(Math.min(field.left, window.innerWidth - width), 0)}px`;
    }
    function popup(list: HTMLElement) {
        list.showPopover();
        $effect(() => {
            // The input can move and the list can change size while this is open
            void [style, matches];
            place(list);
        });
        const update = () => place(list);
        window.addEventListener("scroll", update, true);
        window.addEventListener("resize", update);
        return () => {
            window.removeEventListener("scroll", update, true);
            window.removeEventListener("resize", update);
        };
    }
</script>

<input
    {...rest}
    bind:this={input}
    type="text"
    role="combobox"
    aria-autocomplete="list"
    aria-expanded={visible}
    aria-controls={id}
    aria-activedescendant={visible && active >= 0 ? `${id}-${active}` : undefined}
    autocomplete="off"
    spellcheck={false}
    {value}
    {style}
    onfocus={(e) => {
        e.currentTarget.select();
        query = "";
        active = -1;
        open = true;
    }}
    oninput={(e) => {
        query = input.value;
        active = -1;
        open = true;
        oninput?.(e);
    }}
    onkeydown={handleKeyDown}
    onblur={(e) => {
        open = false;
        const next = input.value.trim();
        if (next !== value) oncommit(next);
        input.value = value;
        onblur?.(e);
    }}
/>

{#if visible}
    <div
        {id}
        popover="manual"
        role="listbox"
        aria-label={rest["aria-label"]}
        class="fixed inset-auto m-0 max-h-48 overflow-y-auto border bg-panel-light font-mono text-xs text-foreground"
        onwheel={(e) => e.stopPropagation()}
        {@attach popup}
    >
        {#each matches as option, i (option)}
            <!-- The input handles the keyboard -->
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
                id="{id}-{i}"
                role="option"
                tabindex="-1"
                aria-selected={i === active}
                class={[
                    "cursor-pointer px-2 py-1 whitespace-pre",
                    i === active ? "bg-primary/10" : "hover:bg-panel-dark",
                ]}
                onmousedown={(e) => e.preventDefault()}
                onclick={(e) => {
                    // This would focus the input again if it's in a label
                    e.preventDefault();
                    finish(option);
                }}
                {@attach (item) => {
                    if (i === active) item.scrollIntoView({ block: "nearest" });
                }}
            >
                {option}
            </div>
        {/each}
    </div>
{/if}
