<script lang="ts">
    import type { Bounds, ComponentProps, Handedness, Orientation } from "circuitsim-wasm";
    import { BUBBLE_SIZE, GRID_SIZE as G, LINE_HEIGHT } from "@/lib/consts";
    import { signalColor, typeName } from "@/lib/display";
    import { isHorizontal } from "@/lib/geometry";
    import BitText from "./BitText.svelte";

    let {
        props,
        label = "",
        bounds,
        value = "",
        editing = false,
    }: {
        props: ComponentProps;
        label?: string;
        bounds: Bounds;
        /** value of a probe or pin */
        value?: string;
        /** whether text is being edited, which hides the placeholder */
        editing?: boolean;
    } = $props();

    const degrees: Record<Orientation, number> = { East: 0, South: 90, West: 180, North: 270 };
    export function rotation(orientation: Orientation, width: number, height: number) {
        const [w, h] = isHorizontal(orientation) ? [width, height] : [height, width];
        return `translate(${width / 2} ${height / 2}) rotate(${degrees[orientation]}) translate(${-w / 2} ${-h / 2})`;
    }

    const width = $derived(bounds.max.x - bounds.min.x);
    const height = $derived(bounds.max.y - bounds.min.y);
    const w = $derived(width * G);
    const h = $derived(height * G);

    // `b` is the space taken by the bubble of a negated gate.
    const bodies = {
        and: (b: number) => `M 0 0 H ${(2 - b) * G}
            A ${2 * G} ${2 * G} 180 1 1 ${(2 - b) * G} ${4 * G} H 0 Z`,
        or: (b: number) => `M 0 0
            Q ${(3 - b / 2) * G} 0 ${(4 - b) * G} ${2 * G}
            Q ${(3 - b / 2) * G} ${4 * G} 0 ${4 * G}
            A ${G} ${2 * G} 0 0 0 0 0 Z`,
        xor: (b: number) => `M ${0.5 * G} 0
            Q ${(3 - b / 2) * G} 0 ${(4 - b) * G} ${2 * G}
            Q ${(3 - b / 2) * G} ${4 * G} ${0.5 * G} ${4 * G}
            A ${(5 / 6) * G} ${2 * G} 0 0 0 ${0.5 * G} 0 Z`,
    };
    const gates = {
        And: { body: "and", negated: false },
        Or: { body: "or", negated: false },
        Xor: { body: "xor", negated: false },
        Nand: { body: "and", negated: true },
        Nor: { body: "or", negated: true },
        Xnor: { body: "xor", negated: true },
    } as const;

    const operators = {
        Adder: "M -5 0 h 10 M 0 -5 v 10",
        Subtractor: "M -5 0 h 10",
        Multiplier: "M -4 -4 l 8 8 M -4 4 l 8 -8",
        Divider: "M -5 0 h 10 M 0 -5 v 2 M 0 3 v 2",
        Negator: "M -7 0 h 5 M 1 -3 l 6 6 M 1 3 l 6 -6",
    };
    const shifts = {
        LogicalLeft: "M 6 0 h -12 m 5 -5 l -5 5 l 5 5",
        LogicalRight: "M -6 0 h 12 m -5 -5 l 5 5 l -5 5",
        ArithmeticRight: "M -10 0 h 2 m 2 0 h 12 m -5 -5 l 5 5 l -5 5",
        RotateLeft: "M -4 -7 h 10 v 10 h -12 m 5 -5 l -5 5 l 5 5",
        RotateRight: "M 4 -7 h -10 v 10 h 12 m -5 -5 l 5 5 l -5 5",
    };
    const arrows = { North: "↑", East: "→", South: "↓", West: "←" };
    const extensions = { Zero: "0", One: "1", Sign: "sign" };

    /** Pins with 1 bit are filled with the color of their value, like wires. */
    const pinColor = $derived(
        props.type === "Pin" && value.length === 1
            ? signalColor({ value, issue: undefined })
            : undefined,
    );
    const pinTextColor = $derived(
        pinColor && (value === "1" ? "var(--color-wire-high-foreground)" : "var(--color-white)"),
    );

    const points = (list: [number, number][]) => list.map(([x, y]) => `${x},${y}`).join(" ");

    function trapezoid(orientation: Orientation) {
        const [main, cross] = isHorizontal(orientation) ? [w, h] : [h, w];
        return points([
            [0, 0],
            [main, G],
            [main, cross - G],
            [0, cross],
        ]);
    }

    /** Where to mark a port on the given side, `offset` away from the top or left. */
    function besidePort(side: Orientation, offset: number) {
        const inset = 0.65 * G;
        return isHorizontal(side)
            ? { x: side === "West" ? inset : w - inset, y: offset }
            : { x: offset, y: side === "North" ? inset : h - inset };
    }

    /** Where to mark the first input or output of a plexer. */
    function firstPort(side: Orientation, handedness: Handedness) {
        const length = isHorizontal(side) ? h : w;
        return besidePort(side, handedness === "DownRight" ? G : length - G);
    }

    const alignments = {
        Left: { x: 0, anchor: "start" },
        Center: { x: 0.5, anchor: "middle" },
        Right: { x: 1, anchor: "end" },
    } as const;

    const opposite = { East: "West", West: "East", North: "South", South: "North" } as const;

    const splitter = $derived.by(() => {
        if (props.type !== "Splitter") return "";
        const { orientation, handedness } = props;
        const length = isHorizontal(orientation) ? height : width;
        // Starts facing east with the joined port in the top left
        const point = (x: number, y: number) => {
            if (orientation === "West" || orientation === "North") x = 2 - x;
            if (handedness === "DownRight") y = length - y;
            return isHorizontal(orientation) ? `${x * G} ${y * G}` : `${y * G} ${x * G}`;
        };
        const outputs = Array.from({ length: length / 2 }, (_, i) => 2 * (i + 1));
        return [
            `M ${point(0, 0)} L ${point(1, 1)} L ${point(1, length)}`,
            ...outputs.map((y) => `M ${point(1, y)} L ${point(2, y)}`),
        ].join(" ");
    });

    const tunnel = $derived.by(() => {
        if (props.type !== "Tunnel") return { outline: "", x: 0, y: 0 };
        const tip = G / 2;
        const left = props.orientation === "West" ? tip : 0;
        const right = props.orientation === "East" ? w - tip : w;
        const top = props.orientation === "North" ? tip : 0;
        const bottom = props.orientation === "South" ? h - tip : h;
        const x = (left + right) / 2;
        const y = (top + bottom) / 2;

        const outline: [number, number][] = [[left, top]];
        if (props.orientation === "North") outline.push([x, 0]);
        outline.push([right, top]);
        if (props.orientation === "East") outline.push([w, y]);
        outline.push([right, bottom]);
        if (props.orientation === "South") outline.push([x, h]);
        outline.push([left, bottom]);
        if (props.orientation === "West") outline.push([0, y]);
        return { outline: points(outline), x, y };
    });
</script>

{#snippet text(content: string, x: number, y: number)}
    <text
        {x}
        {y}
        text-anchor="middle"
        stroke="none"
        class="pointer-events-none translate-y-[0.5cap] fill-black font-mono text-xs whitespace-pre select-none"
    >
        {content}
    </text>
{/snippet}

{#snippet mark(content: string, { x, y }: { x: number; y: number }, color = "var(--color-black)")}
    <text
        {x}
        {y}
        text-anchor="middle"
        fill={color}
        stroke="none"
        class="pointer-events-none translate-y-[0.5cap] font-mono text-xxs select-none"
    >
        {content}
    </text>
{/snippet}

<g fill="var(--color-component-fill)" stroke="var(--color-component-stroke)">
    {#if props.type === "Gate"}
        {const { body, negated } = $derived(gates[props.kind])}
        <g transform={rotation(props.orientation, w, h)}>
            {#if body === "xor"}
                <path d="M 0 {4 * G} A {G} {2 * G} 0 0 0 0 0" fill="none" />
            {/if}
            <path d={bodies[body](negated ? BUBBLE_SIZE : 0)} />
            {#if negated}
                <circle cx={(4 - BUBBLE_SIZE / 2) * G} cy={2 * G} r={(BUBBLE_SIZE / 2) * G} />
            {/if}
        </g>
    {:else if props.type === "Not"}
        <g transform={rotation(props.orientation, w, h)}>
            <path d="M 0 0 L {(3 - BUBBLE_SIZE) * G} {G} L 0 {2 * G} Z" />
            <circle cx={(3 - BUBBLE_SIZE / 2) * G} cy={G} r={(BUBBLE_SIZE / 2) * G} />
        </g>
    {:else if props.type === "TriState"}
        <g transform={rotation(props.orientation, w, h)}>
            <path d="M 0 0 L {2 * G} {G} L 0 {2 * G} Z" />
        </g>
    {:else if props.type === "Mux"}
        <g transform={rotation(props.orientation, w, h)}>
            <polygon points={trapezoid(props.orientation)} />
        </g>
        {@render mark(
            "0",
            firstPort(opposite[props.orientation], props.handedness),
            "var(--color-component-stroke)",
        )}
    {:else if props.type === "Demux" || props.type === "Decoder"}
        <g transform={rotation(opposite[props.orientation], w, h)}>
            <polygon points={trapezoid(props.orientation)} />
        </g>
        {@render mark(
            "0",
            firstPort(props.orientation, props.handedness),
            "var(--color-component-stroke)",
        )}
    {:else if
        props.type === "Adder" ||
        props.type === "Subtractor" ||
        props.type === "Multiplier" ||
        props.type === "Divider" ||
        props.type === "Negator" ||
        props.type === "Shifter"
    }
        <rect width={w} height={h} />
        <path
            d={props.type === "Shifter" ? shifts[props.shift_type] : operators[props.type]}
            transform="translate({w / 2} {h / 2})"
            stroke="var(--color-black)"
            stroke-width="2"
        />
        {#if props.type === "Negator"}
            <!-- Marks the output, since the ports look the same -->
            <polygon
                points="-4,-3 0,0 -4,3"
                transform="{rotation(props.orientation, w, h)} translate({w - 4} {h / 2})"
                fill="var(--color-component-stroke)"
                stroke="none"
            />
        {/if}
    {:else if props.type === "Comparator"}
        <rect width={w} height={h} />
        {#each ["<", "=", ">"] as symbol, i (symbol)}
            {@render mark(symbol, besidePort(props.orientation, (i + 1) * G))}
        {/each}
    {:else if props.type === "BitExtender"}
        {const sizes = $derived([props.in_bitsize, props.out_bitsize])}
        <rect width={w} height={h} />
        {@render mark(extensions[props.ext_type], { x: w / 2, y: 9 })}
        {@render mark(
            (props.orientation === "West" ? sizes.toReversed() : sizes).join(
                arrows[props.orientation],
            ),
            { x: w / 2, y: h / 2 },
        )}
        {@render mark("extend", { x: w / 2, y: h - 9 })}
    {:else if props.type === "Splitter"}
        <path
            d={splitter}
            fill="none"
            stroke="var(--color-wire-multi)"
            stroke-width="3"
            stroke-linecap="square"
        />
    {:else if props.type === "Tunnel"}
        <polygon points={tunnel.outline} />
        {@render text(label, tunnel.x, tunnel.y)}
    {:else if props.type === "Constant"}
        <rect width={w} height={h} fill="var(--color-component-fill-muted)" />
    {:else if props.type === "Probe"}
        <rect width={w} height={h} rx={G} fill="var(--color-component-fill-muted)" />
    {:else if props.type === "Pin"}
        <rect
            width={w}
            height={h}
            rx={props.is_input ? 0 : G}
            fill={pinColor}
            stroke={pinColor && `color-mix(in oklab, ${pinColor}, black 35%)`}
        />
    {:else if props.type === "Power"}
        <path
            d="M 0 0 H {w} M {w / 2} 0 V {h}"
            fill="none"
            stroke="var(--color-wire-high)"
            stroke-width="2"
        />
    {:else if props.type === "Ground"}
        <path
            d="M {w / 2} 0 V {h / 2} M 0 {h / 2} H {w} L {w / 2} {h} Z"
            fill="none"
            stroke="var(--color-wire-low)"
            stroke-width="2"
        />
    {:else if props.type === "Text"}
        <g stroke="none" class="pointer-events-none fill-foreground font-mono text-xs select-none">
            {#if editing || label}
                {const { x, anchor } = $derived(alignments[props.alignment])}
                {const lines = $derived(label.split("\n"))}
                {#each lines as line, i (i)}
                    <text
                        x={x * w}
                        y={h / 2 + (i - (lines.length - 1) / 2) * LINE_HEIGHT * G}
                        text-anchor={anchor}
                        class="translate-y-[0.5cap] whitespace-pre"
                    >
                        {line}
                    </text>
                {/each}
            {:else}
                <text
                    x={w / 2}
                    y={h / 2}
                    text-anchor="middle"
                    class="translate-y-[0.5cap] font-serif text-lg font-bold"
                >
                    T
                </text>
            {/if}
        </g>
    {:else}
        <!-- TODO: subcircuit -->
        <rect width={w} height={h} />
        {@render text(typeName(props)[0], w / 2, h / 2)}
    {/if}
</g>

{#if props.type === "Constant"}
    <BitText value={props.value} {width} />
{:else if props.type === "Probe" || props.type === "Pin"}
    <BitText {value} {width} color={pinTextColor} />
{/if}
