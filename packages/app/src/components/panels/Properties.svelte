<script lang="ts">
    import type {
        Alignment,
        BitExtender,
        ComponentProps,
        ComponentView,
        Handedness,
        Multiplier,
        Orientation,
        Shifter,
    } from "circuitsim-wasm";
    import type { Snippet } from "svelte";
    import { isLabelInside, typeName } from "@/lib/display";
    import { editor } from "@/lib/editor.svelte";
    import { isHorizontal } from "@/lib/geometry";
    import { gateKinds, getBitsize, withBitsize } from "@/lib/palette";
    import { settings } from "@/lib/settings.svelte";
    import { countOutputs, formatOutputs, parseOutputs, splitEvenly } from "@/lib/splitter";
    import BitGroups from "../fields/BitGroups.svelte";
    import Checkbox from "../fields/Checkbox.svelte";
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
    const signednesses: { label: string; value: Multiplier["signedness"] }[] = [
        { label: "Unsigned", value: "Unsigned" },
        { label: "Signed", value: "TwosComplement" },
    ];
    const shiftTypes: { label: string; value: Shifter["shift_type"] }[] = [
        { label: "Logical Left", value: "LogicalLeft" },
        { label: "Logical Right", value: "LogicalRight" },
        { label: "Rotate Left", value: "RotateLeft" },
        { label: "Rotate Right", value: "RotateRight" },
        { label: "Arithmetic Right", value: "ArithmeticRight" },
    ];
    const extensionTypes: { label: string; value: BitExtender["ext_type"] }[] = [
        { label: "Zero", value: "Zero" },
        { label: "One", value: "One" },
        { label: "Sign", value: "Sign" },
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
    const outputs = $derived(
        common((p) => (p.type === "Splitter" ? countOutputs(p.bit_outputs) : undefined)),
    );
    const outputBits = $derived(
        common((p) => (p.type === "Splitter" ? formatOutputs(p.bit_outputs) : undefined)),
    );
    const minBitsize = $derived(Math.min(...specs.map((s) => getBitsize(s.props) ?? 64)));
    const signedness = $derived(common((p) => ("signedness" in p ? p.signedness : undefined)));
    const shiftType = $derived(common((p) => ("shift_type" in p ? p.shift_type : undefined)));
    const inBitsize = $derived(common((p) => ("in_bitsize" in p ? p.in_bitsize : undefined)));
    const outBitsize = $derived(common((p) => ("out_bitsize" in p ? p.out_bitsize : undefined)));
    const extensionType = $derived(common((p) => ("ext_type" in p ? p.ext_type : undefined)));
    const inputs = $derived(common((p) => ("n_inputs" in p ? p.n_inputs : undefined)));
    const orientation = $derived(common((p) => ("orientation" in p ? p.orientation : undefined)));
    const handedness = $derived(common((p) => ("handedness" in p ? p.handedness : undefined)));
    const horizontal = $derived(
        common((p) => ("orientation" in p ? isHorizontal(p.orientation) : undefined)),
    );
    const handednesses = $derived.by((): { label: string; name?: string; value: Handedness }[] => {
        if (horizontal?.value === undefined) {
            return [
                { label: "T/L", name: "Top/Left", value: "TopLeft" },
                { label: "B/R", name: "Bottom/Right", value: "DownRight" },
            ];
        }
        return [
            { label: horizontal.value ? "Top" : "Left", value: "TopLeft" },
            { label: horizontal.value ? "Bottom" : "Right", value: "DownRight" },
        ];
    });
    const alignment = $derived(common((p) => (p.type === "Text" ? p.alignment : undefined)));
    const hasProperties = $derived(
        kind ||
            bitsize ||
            signedness ||
            shiftType ||
            inBitsize ||
            outBitsize ||
            extensionType ||
            selsize ||
            inputs ||
            orientation ||
            handedness ||
            alignment,
    );

    function getValue(props: ComponentProps, { ports }: ComponentView) {
        if (props.type === "Constant") return props.value;
        return props.type === "Probe" ? editor.signalOf(ports[0]).value : undefined;
    }
    const binary = $derived(common(getValue));
    /** The bitsize of the smallest selected value. */
    const valueSize = $derived(
        Math.min(...selected.map((c) => getValue(c.spec.props, c)?.length ?? 0)),
    );
    const signable = $derived(valueSize >= 2);
    const signed = $derived(signable && settings.signedDecimals);
    const decimal = $derived.by(() => {
        const bits = binary?.value;
        if (bits === undefined) return undefined;
        if (!/^[01]+$/.test(bits)) return "";
        const value = BigInt(`0b${bits}`);
        return (signed ? BigInt.asIntN(bits.length, value) : value).toString();
    });
    const isConstant = $derived(specs.every((s) => s.props.type === "Constant"));

    function setOutputBits(input: string) {
        try {
            const bit_outputs = parseOutputs(input, minBitsize);
            editor.updateSelectedProps((p) => (p.type === "Splitter" ? { ...p, bit_outputs } : p));
        } catch (e) {
            editor.showError(e);
        }
    }
    function setConstant(value: bigint) {
        editor.updateSelectedProps((p) => {
            if (p.type !== "Constant") return p;
            const size = p.value.length;
            // Negative numbers are sign extended to the size of each constant
            return { ...p, value: BigInt.asUintN(size, value).toString(2).padStart(size, "0") };
        });
    }
    function setDecimal(input: string) {
        const bits = BigInt(valueSize);
        const min = signed ? -(2n ** (bits - 1n)) : 0n;
        const max = 2n ** (signed ? bits - 1n : bits) - 1n;
        const value = /^-?\d{1,20}$/.test(input) ? BigInt(input) : null;
        if (value === null || value < min || value > max) {
            editor.showError(`Enter a number from ${min} to ${max}`);
        } else {
            setConstant(value);
        }
    }
    function setBinary(input: string) {
        const value = /^[01]{1,64}$/.test(input) ? BigInt(`0b${input}`) : null;
        if (value === null || value >= 2n ** BigInt(valueSize)) {
            editor.showError(`Enter up to ${valueSize} binary digit${valueSize !== 1 ? "s" : ""}`);
        } else {
            setConstant(value);
        }
    }
</script>

{#snippet section(id: string, title: string, content: Snippet)}
    <Section id="properties/{id}" {title}>
        <div class="divide-y text-xs">{@render content()}</div>
    </Section>
{/snippet}

{#snippet global()}
    <div class="space-y-2 px-4 py-3">
        <NumberField
            label="Default Bitsize"
            value={editor.defaultBitsize}
            min={1}
            max={64}
            oncommit={(value) => (editor.defaultBitsize = value)}
        />
    </div>
{/snippet}

{#snippet circuit()}
    <div class="space-y-2 px-4 py-3">
        {#key editor.circuit.id}
            <TextField
                label="Name"
                value={editor.circuit.name}
                oncommit={(name) => editor.renameCircuit(editor.circuit.id, name)}
            />
        {/key}
    </div>
{/snippet}

{#snippet components()}
    {#if only || labelLocation}
        <div class="space-y-2 px-4 py-3">
            {#if only}
                {const { type } = $derived(only.spec.props)}
                {#key only.id}
                    <TextField
                        label={type === "Text" ? "Text" : type === "Tunnel" ? "Name" : "Label"}
                        value={only.spec.label}
                        multiline={type === "Text"}
                        mono={type === "Tunnel"}
                        options={type === "Tunnel" ? editor.otherTunnelNames(only.id) : undefined}
                        oncommit={(label) => editor.updateSelected((s) => ({ ...s, label }))}
                    />
                {/key}
            {/if}
            {#if labelLocation}
                <Segmented
                    label="Label Side"
                    options={orientations}
                    value={labelLocation.value}
                    onselect={(labelLocation) =>
                        editor.updateSelected((s) => ({ ...s, labelLocation }))
                    }
                />
            {/if}
        </div>
    {/if}
    {#if hasProperties}
        <div class="space-y-2 px-4 py-3">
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
            {#if signedness}
                <Segmented
                    label="Signedness"
                    options={signednesses}
                    value={signedness.value}
                    onselect={(signedness) =>
                        editor.updateSelectedProps((p) =>
                            "signedness" in p ? { ...p, signedness } : p,
                        )
                    }
                />
            {/if}
            {#if shiftType}
                <Segmented
                    label="Shift Type"
                    options={shiftTypes}
                    value={shiftType.value}
                    columns={2}
                    stacked
                    onselect={(shift_type) =>
                        editor.updateSelectedProps((p) =>
                            "shift_type" in p ? { ...p, shift_type } : p,
                        )
                    }
                />
            {/if}
            {#if inBitsize}
                <NumberField
                    label="Input Bitsize"
                    value={inBitsize.value}
                    min={1}
                    max={64}
                    oncommit={(in_bitsize) =>
                        editor.updateSelectedProps((p) =>
                            "in_bitsize" in p ? { ...p, in_bitsize } : p,
                        )
                    }
                />
            {/if}
            {#if outBitsize}
                <NumberField
                    label="Output Bitsize"
                    value={outBitsize.value}
                    min={1}
                    max={64}
                    oncommit={(out_bitsize) =>
                        editor.updateSelectedProps((p) =>
                            "out_bitsize" in p ? { ...p, out_bitsize } : p,
                        )
                    }
                />
            {/if}
            {#if extensionType}
                <Segmented
                    label="Extension"
                    options={extensionTypes}
                    value={extensionType.value}
                    onselect={(ext_type) =>
                        editor.updateSelectedProps((p) =>
                            "ext_type" in p ? { ...p, ext_type } : p,
                        )
                    }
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
                        editor.updateSelectedProps((p) =>
                            "n_inputs" in p ? { ...p, n_inputs } : p,
                        )
                    }
                />
            {/if}
            {#if orientation}
                <Segmented
                    label="Orientation"
                    options={orientations}
                    value={orientation.value}
                    onselect={(orientation) =>
                        editor.updateSelectedProps((p) =>
                            "orientation" in p ? { ...p, orientation } : p,
                        )
                    }
                />
            {/if}
            {#if handedness}
                <Segmented
                    label="Handedness"
                    options={handednesses}
                    value={handedness.value}
                    onselect={(handedness) =>
                        editor.updateSelectedProps((p) =>
                            "handedness" in p ? { ...p, handedness } : p,
                        )
                    }
                />
            {/if}
            {#if alignment}
                <Segmented
                    label="Alignment"
                    options={alignments}
                    value={alignment.value}
                    onselect={(alignment) =>
                        editor.updateSelectedProps((p) =>
                            p.type === "Text" ? { ...p, alignment } : p,
                        )
                    }
                />
            {/if}
        </div>
    {/if}
    {#if outputs}
        <div class="space-y-2 px-4 py-3">
            <NumberField
                label="Outputs"
                value={outputs.value}
                min={1}
                max={minBitsize}
                oncommit={(outputs) =>
                    editor.updateSelectedProps((p) =>
                        p.type === "Splitter"
                            ? { ...p, bit_outputs: splitEvenly(p.bitsize, outputs) }
                            : p,
                    )
                }
            />
            {#if
                outputBits?.value !== undefined &&
                bitsize?.value !== undefined &&
                specs[0].props.type === "Splitter"
            }
                <BitGroups
                    bitsize={bitsize.value}
                    value={specs[0].props.bit_outputs}
                    oncommit={(bit_outputs) =>
                        editor.updateSelectedProps((p) =>
                            p.type === "Splitter" ? { ...p, bit_outputs } : p,
                        )
                    }
                />
            {/if}
            {#if outputBits}
                <TextField
                    label="Output Bits"
                    value={outputBits.value}
                    mono
                    stacked
                    oncommit={setOutputBits}
                />
            {/if}
        </div>
    {/if}
    {#if binary}
        <div class="space-y-2 px-4 py-3">
            {#key selected.map((c) => c.id).join()}
                <TextField
                    label="Binary"
                    value={binary.value}
                    mono
                    stacked
                    oncommit={isConstant ? setBinary : undefined}
                />
                <div class="relative">
                    <TextField
                        label="Decimal"
                        value={decimal}
                        mono
                        stacked
                        oncommit={isConstant ? setDecimal : undefined}
                    />
                    {#if signable}
                        <div class="absolute top-0 right-0">
                            <Checkbox
                                label="Two's Complement"
                                bind:checked={settings.signedDecimals}
                            />
                        </div>
                    {/if}
                </div>
            {/key}
        </div>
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
