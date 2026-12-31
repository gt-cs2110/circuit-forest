<script lang="ts">
    import type {
        Alignment,
        ComponentProps,
        ComponentView,
        Handedness,
        Orientation,
    } from "circuitsim-wasm";
    import type { Snippet } from "svelte";
    import { isLabelInside, typeName } from "@/lib/display";
    import { editor } from "@/lib/editor.svelte";
    import { gateKinds, getBitsize, withBitsize } from "@/lib/palette";
    import NumberField from "../fields/NumberField.svelte";
    import Segmented from "../fields/Segmented.svelte";
    import TextField from "../fields/TextField.svelte";
    import Section from "../layout/Section.svelte";

    const orientations: { label: string; name: string; value: Orientation }[] = [
        { label: "N", name: "North", value: "North" },
        { label: "E", name: "East", value: "East" },
        { label: "S", name: "South", value: "South" },
        { label: "W", name: "West", value: "West" },
    ];
    const handednesses: { label: string; value: Handedness }[] = [
        { label: "Top/Left", value: "TopLeft" },
        { label: "Bottom/Right", value: "DownRight" },
    ];
    const alignments: { label: string; value: Alignment }[] = [
        { label: "Left", value: "Left" },
        { label: "Center", value: "Center" },
        { label: "Right", value: "Right" },
    ];
    const gates = gateKinds.map((kind) => ({ label: kind.toUpperCase(), value: kind }));

    const selected = $derived(editor.selectedComponents);
    const only = $derived(selected.length === 1 ? selected[0] : null);
    const specs = $derived(selected.map((c) => c.spec));

    /**
     * Gets a property which every selected component has.
     *
     * Returns return null if any of them don't have it, and the value is undefined if values are different.
     */
    function common<T>(get: (props: ComponentProps, component: ComponentView) => T | undefined) {
        const values = selected.map((c) => get(c.spec.props, c));
        if (values.length === 0 || values.includes(undefined)) return null;
        return { value: values.every((v) => v === values[0]) ? values[0] : undefined };
    }
    const labelLocation = $derived(
        common((p, { spec }) => (isLabelInside(p) ? undefined : spec.labelLocation)),
    );
    const kind = $derived(common((p) => (p.type === "Gate" ? p.kind : undefined)));
    const bitsize = $derived(common(getBitsize));
    const selsize = $derived(common((p) => ("selsize" in p ? p.selsize : undefined)));
    const inputs = $derived(common((p) => ("n_inputs" in p ? p.n_inputs : undefined)));
    const orientation = $derived(common((p) => ("orientation" in p ? p.orientation : undefined)));
    const handedness = $derived(common((p) => ("handedness" in p ? p.handedness : undefined)));
    const alignment = $derived(common((p) => (p.type === "Text" ? p.alignment : undefined)));
    const binary = $derived(
        common((p, { ports }) => {
            if (p.type === "Constant") return p.value;
            return p.type === "Probe" ? ports[0].value : undefined;
        }),
    );
    const decimal = $derived.by(() => {
        const bits = binary?.value;
        if (bits === undefined) return undefined;
        return /^[01]+$/.test(bits) ? BigInt(`0b${bits}`).toString() : "";
    });
    const isConstant = $derived(specs.every((s) => s.props.type === "Constant"));

    function setConstant(input: string, base: 2 | 10) {
        const valid = base === 2 ? /^[01]{1,64}$/ : /^\d{1,20}$/;
        const binary = valid.test(input)
            ? BigInt(base === 2 ? `0b${input}` : input).toString(2)
            : null;
        const size = Math.min(...specs.map((s) => getBitsize(s.props) ?? 0));
        if (binary === null || binary.length > size) {
            editor.showError(
                base === 2
                    ? `Enter up to ${size} binary digits`
                    : `Enter a number up to ${size} bits`,
            );
            return;
        }
        editor.updateSelectedProps((p) =>
            p.type === "Constant" ? { ...p, value: binary.padStart(p.value.length, "0") } : p,
        );
    }
</script>

{#snippet section(id: string, title: string, content: Snippet)}
    <Section id="properties/{id}" {title}>
        <div class="space-y-4 px-4 py-3 text-xs">{@render content()}</div>
    </Section>
{/snippet}

{#snippet global()}
    <NumberField
        label="Default Bitsize"
        value={editor.defaultBitsize}
        min={1}
        max={64}
        oncommit={(value) => (editor.defaultBitsize = value)}
    />
{/snippet}

{#snippet circuit()}
    {#key editor.circuit.id}
        <TextField
            label="Name"
            value={editor.circuit.name}
            oncommit={(name) => editor.renameCircuit(name)}
        />
    {/key}
{/snippet}

{#snippet components()}
    {#if only}
        {#key only.id}
            <TextField
                label={only.spec.props.type === "Text" ? "Text" : "Label"}
                value={only.spec.label}
                multiline={only.spec.props.type === "Text"}
                oncommit={(label) => editor.updateSelected((s) => ({ ...s, label }))}
            />
        {/key}
    {/if}
    {#if labelLocation}
        <Segmented
            label="Label Orientation"
            options={orientations}
            value={labelLocation.value}
            onselect={(labelLocation) => editor.updateSelected((s) => ({ ...s, labelLocation }))}
        />
    {/if}
    {#if kind}
        <Segmented
            label="Function"
            options={gates}
            value={kind.value}
            columns={3}
            onselect={(kind) =>
                editor.updateSelectedProps((p) => (p.type === "Gate" ? { ...p, kind } : p))
            }
        />
    {/if}
    {#if bitsize}
        <NumberField
            label="Bitsize"
            value={bitsize.value}
            min={1}
            max={64}
            oncommit={(value) => editor.updateSelectedProps((p) => withBitsize(p, value))}
        />
    {/if}
    {#if selsize}
        <NumberField
            label="Selector Bits"
            value={selsize.value}
            min={1}
            max={6}
            oncommit={(selsize) =>
                editor.updateSelectedProps((p) => ("selsize" in p ? { ...p, selsize } : p))
            }
        />
    {/if}
    {#if inputs}
        <NumberField
            label="Inputs"
            value={inputs.value}
            min={2}
            max={8}
            oncommit={(n_inputs) =>
                editor.updateSelectedProps((p) => ("n_inputs" in p ? { ...p, n_inputs } : p))
            }
        />
    {/if}
    {#if orientation}
        <Segmented
            label="Orientation"
            options={orientations}
            value={orientation.value}
            onselect={(orientation) =>
                editor.updateSelectedProps((p) => ("orientation" in p ? { ...p, orientation } : p))
            }
        />
    {/if}
    {#if handedness}
        <Segmented
            label="Handedness"
            options={handednesses}
            value={handedness.value}
            onselect={(handedness) =>
                editor.updateSelectedProps((p) => ("handedness" in p ? { ...p, handedness } : p))
            }
        />
    {/if}
    {#if alignment}
        <Segmented
            label="Alignment"
            options={alignments}
            value={alignment.value}
            onselect={(alignment) =>
                editor.updateSelectedProps((p) => (p.type === "Text" ? { ...p, alignment } : p))
            }
        />
    {/if}
    {#if binary}
        {#key selected.map((c) => c.id).join()}
            <TextField
                label="Decimal"
                value={decimal}
                mono
                oncommit={isConstant ? (input) => setConstant(input, 10) : undefined}
            />
            <TextField
                label="Binary"
                value={binary.value}
                mono
                oncommit={isConstant ? (input) => setConstant(input, 2) : undefined}
            />
        {/key}
    {/if}
{/snippet}

<h1
    class="flex h-9 shrink-0 items-center border-b bg-panel-light px-4 text-sm font-semibold text-foreground-highlight"
>
    Properties
</h1>
<div class="overflow-y-auto">
    {@render section("global", "Global", global)}
    {@render section("circuit", editor.circuit.name, circuit)}
    {#if selected.length > 0}
        {@render section(
            "selected",
            only ? typeName(only.spec.props) : `${selected.length} Components`,
            components,
        )}
    {/if}
</div>
