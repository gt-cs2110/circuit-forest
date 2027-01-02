<script lang="ts">
    import {
        componentShape,
        type Bounds,
        type ComponentId,
        type ComponentView,
        type Orientation,
        type Point,
        type Segment,
    } from "circuitsim-wasm";
    import { onMount } from "svelte";
    import { DOT_RADIUS, DRAG_THRESHOLD, GRID_SIZE, LABEL_GAP, LINE_HEIGHT } from "@/lib/consts";
    import {
        bitCells,
        isLabelInside,
        issueLabels,
        issueNames,
        junctions,
        signalColor,
        toggleableBits,
    } from "@/lib/display";
    import { editor } from "@/lib/editor.svelte";
    import { commitFocused, isTextField } from "@/lib/focus";
    import {
        add,
        boundsOf,
        midpoint,
        directions,
        equal,
        intersects,
        keepOnCanvas,
        maxPoint,
        minPoint,
        round,
        sub,
        wireId,
        wirePath,
        type WireId,
    } from "@/lib/geometry";
    import { onMenu, showContextMenu } from "@/lib/menu";
    import { zoomBy, zoomScale, zoomTo, zoomToFit } from "@/lib/zoom";
    import Combobox from "../fields/Combobox.svelte";
    import LiveTextarea from "../fields/LiveTextarea.svelte";
    import ComponentShape from "./ComponentShape.svelte";

    /** What the pointer is currently doing. All positions are in grid units except for `pan`. */
    type Gesture =
        | { type: "pan"; grab: Point }
        | { type: "marquee"; start: Point; end: Point }
        | { type: "move"; start: Point; delta: Point }
        /** active until shift is released */
        | { type: "nudge"; delta: Point }
        | {
              type: "wire";
              start: Point;
              end: Point;
              horizontalFirst: boolean;
              /** what gets selected if the pointer doesn't move */
              from: { wire: WireId } | { component: ComponentId };
              additive: boolean;
          };

    type Target = { port: Point } | { wire: WireId };

    let container: HTMLDivElement;
    let gesture = $state.raw<Gesture | null>(null);
    /** Position in pixels */
    let pointer = $state.raw<Point | null>(null);
    /** Whether shift is held */
    let shift = $state(false);
    let hovered = $state.raw<Target | null>(null);
    /** The port or wire whose value is shown, and the point on it which was clicked. */
    let inspected = $state.raw<{ target: Target; position: Point } | null>(null);

    let editingId = $state.raw<ComponentId | null>(null);
    /** The component whose label is being edited on the canvas. */
    const editing = $derived(editor.view.components.find((c) => c.id === editingId));

    const scale = $derived(zoomScale(editor.zoomLevel));
    const cell = $derived(GRID_SIZE * scale);
    const offset = $derived(editor.viewport.offset);

    // points are drawn in the middle of cells so that ones on the edge aren't cut off
    const toGrid = (p: Point): Point => ({
        x: (p.x - offset.x) / cell - 0.5,
        y: (p.y - offset.y) / cell - 0.5,
    });

    const delta = $derived(
        gesture?.type === "move" || gesture?.type === "nudge" ? gesture.delta : null,
    );
    const newWires = $derived(
        gesture?.type === "wire"
            ? wirePath(gesture.start, gesture.end, gesture.horizontalFirst)
            : [],
    );
    const marquee = $derived(
        gesture?.type === "marquee" ? boundsOf(gesture.start, gesture.end) : null,
    );

    /** what the components being placed would look like */
    const placingComponents = $derived(
        editor.placing?.components.map((spec) => {
            const { props } = spec;
            const { bounds, ports } = componentShape(props, spec.label);
            return {
                spec,
                bounds: { min: add(bounds.min, spec.origin), max: add(bounds.max, spec.origin) },
                ports: ports.map((p) => ({
                    position: add(p, spec.origin),
                    name: undefined,
                    mesh: undefined,
                    bitsize: undefined,
                })),
                input:
                    props.type === "Pin" && props.isInput ? "0".repeat(props.bitsize) : undefined,
            };
        }) ?? [],
    );
    /** how far the items being placed would move from their original positions */
    const placingOffset = $derived.by(() => {
        if (!editor.placing || !pointer) return null;
        const corners = [
            ...placingComponents.flatMap(({ bounds }) => [bounds.min, bounds.max]),
            ...editor.placing.wires.flatMap(({ start, end }) => [start, end]),
        ];
        const min = minPoint(corners);
        const max = maxPoint(corners);
        const center = midpoint(min, max);
        const ports = placingComponents.flatMap((c) => c.ports.map((p) => p.position));
        return keepOnCanvas(round(sub(toGrid(pointer), center)), minPoint([min, ...ports]));
    });

    /** whether the hovered port or wire still exists. separate so that it isn't checked on every move. */
    const hoveredExists = $derived(hovered !== null && findTarget(hovered) !== undefined);
    /** where a new wire would start from the hovered port or wire */
    const hoverPoint = $derived.by(() => {
        if (!hovered || !hoveredExists || !pointer || gesture || editor.placing || shift)
            return null;
        if ("port" in hovered) return hovered.port;
        return editor.viewport.wires.has(hovered.wire) ? null : round(toGrid(pointer));
    });

    /** The port under the pointer, or which a new wire would end at. */
    const namedPort = $derived.by(() => {
        const point = gesture?.type === "wire" ? gesture.end : hoverPoint;
        // The value is shown in the same place
        if (!point || (inspected && equal(inspected.position, point))) return null;
        return editor.view.components
            .flatMap((c) => c.ports)
            .find((p) => p.name && equal(p.position, point));
    });

    const inspectedItem = $derived(inspected && findTarget(inspected.target));
    const inspectedValue = $derived.by(() => {
        if (!inspectedItem) return null;
        const { value, issue } = editor.signalOf(inspectedItem);
        // Wires without a bitsize don't have any bits
        return value || (issue ? issueNames[issue] : "Z");
    });

    function findTarget(target: Target) {
        if ("wire" in target) {
            return editor.view.wires.find((w) => wireId(w.segment) === target.wire);
        }
        for (const { ports } of editor.view.components) {
            const port = ports.find((p) => equal(p.position, target.port));
            if (port) return port;
        }
    }

    function toPixels(e: MouseEvent): Point {
        const rect = container.getBoundingClientRect();
        return { x: e.clientX - rect.left, y: e.clientY - rect.top };
    }
    const isMac = navigator.userAgent.includes("Mac");
    /** Whether this opens a context menu. Control-clicking does on macOS. */
    const isSecondary = (e: MouseEvent) => e.button === 2 || (isMac && e.button === 0 && e.ctrlKey);
    const isAdditive = (e: MouseEvent) => e.shiftKey || e.metaKey || e.ctrlKey;

    function startGesture(e: PointerEvent, next: Gesture) {
        gesture = next;
        container.setPointerCapture(e.pointerId);
    }

    function handlePointerDownCapture(e: PointerEvent) {
        pointer = toPixels(e);
        // Only text editors are above the svg
        if (e.target !== container && !(e.target instanceof SVGElement)) return;
        // commit any text being edited before the selection changes. sneaky bug
        commitFocused();
        inspected = null;

        if (gesture || isSecondary(e)) {
            e.stopPropagation();
        } else if (e.button === 1 || (e.button === 0 && e.metaKey && e.target === container)) {
            e.stopPropagation();
            e.preventDefault();
            startGesture(e, { type: "pan", grab: sub(pointer, offset) });
        } else if (e.button !== 0) {
            e.stopPropagation();
        } else if (placingOffset) {
            e.stopPropagation();
            editor.place(placingOffset, e.shiftKey);
        }
    }
    function handlePointerDown(e: PointerEvent) {
        if (!isAdditive(e)) editor.viewport.clearSelection();
        const start = toGrid(toPixels(e));
        startGesture(e, { type: "marquee", start, end: start });
    }
    function startMove(e: PointerEvent) {
        startGesture(e, { type: "move", start: toGrid(toPixels(e)), delta: { x: 0, y: 0 } });
    }
    function startWire(e: PointerEvent, from: (Gesture & { type: "wire" })["from"]) {
        e.stopPropagation();
        const start = round(toGrid(toPixels(e)));
        startGesture(e, {
            type: "wire",
            start,
            end: start,
            horizontalFirst: true,
            from,
            additive: isAdditive(e),
        });
    }
    function selectComponent(id: ComponentId, additive: boolean) {
        const { components } = editor.viewport;
        if (components.has(id)) {
            if (additive) components.delete(id);
            return;
        }
        if (!additive) editor.viewport.clearSelection();
        components.add(id);
    }
    function handleComponentDown(e: PointerEvent, id: ComponentId) {
        e.stopPropagation();
        selectComponent(id, isAdditive(e));
        if (editor.viewport.components.has(id)) startMove(e);
    }
    function handleBitDown(e: PointerEvent, id: ComponentId, bit: number) {
        if (!e.shiftKey) return;
        e.stopPropagation();
        editor.toggleBit(id, bit);
    }
    function inspect(e: PointerEvent, target: Target) {
        e.stopPropagation();
        const position = "port" in target ? target.port : round(toGrid(toPixels(e)));
        inspected = { target, position };
    }
    function handlePortDown(e: PointerEvent, component: ComponentId, port: Point) {
        if (e.shiftKey) inspect(e, { port });
        else startWire(e, { component });
    }
    function handleWireDown(e: PointerEvent, segment: Segment) {
        e.stopPropagation();
        const id = wireId(segment);
        if (e.shiftKey) return inspect(e, { wire: id });
        const { wires } = editor.viewport;
        if (!wires.has(id)) startWire(e, { wire: id });
        else if (isAdditive(e)) wires.delete(id);
        else startMove(e);
    }

    /** Where a label outside of its component is attached in pixels at 100% zoom. */
    function labelAnchor(location: Orientation, { min, max }: Bounds): Point {
        const { x, y } = directions[location];
        return {
            x: ((min.x + max.x + x * (max.x - min.x)) / 2) * GRID_SIZE + x * LABEL_GAP,
            y: ((min.y + max.y + y * (max.y - min.y)) / 2) * GRID_SIZE + y * LABEL_GAP,
        };
    }
    function setLabel(label: string) {
        editor.updateSelected((s) => ({ ...s, label }));
    }
    function handleDoubleClick(e: MouseEvent) {
        if (editor.placing) return;
        // The target is always the container since gestures capture the pointer
        const id = document
            .elementFromPoint(e.clientX, e.clientY)
            ?.closest<SVGElement>("[data-component]")?.dataset.component;
        const component = editor.view.components.find((c) => c.id === id);
        if (!component || !isLabelInside(component.spec.props)) return;

        editor.viewport.clearSelection();
        editor.viewport.components.add(component.id);
        editingId = component.id;
    }
    function selectWire(id: WireId) {
        if (editor.viewport.wires.has(id)) return;
        editor.viewport.clearSelection();
        editor.viewport.wires.add(id);
    }
    /** What was right-clicked is already selected by the time this runs. */
    function handleContextMenu(e: MouseEvent) {
        // Text fields have their own menu
        if (isTextField(e.target)) return;
        e.preventDefault();
        if (gesture || editor.placing) {
            gesture = null;
            editor.placing = null;
            return;
        }
        if (e.target === container) editor.viewport.clearSelection();

        if (!editor.hasSelection) {
            const selectAll = { text: "Select All", action: () => editor.selectAll() };
            showContextMenu([{ item: "Paste" }, { item: "Separator" }, selectAll]).catch((e) =>
                editor.showError(e),
            );
            return;
        }

        const { editable } = editor;
        const type = editable?.spec.props.type;
        const edit = {
            text: type === "Tunnel" ? "Edit Name" : type === "Text" ? "Edit Text" : "Edit Label",
            action: () => (editingId = editable?.id ?? null),
        };
        showContextMenu([
            ...(editable ? [edit, { item: "Separator" } as const] : []),
            { item: "Cut" },
            { item: "Copy" },
            { item: "Paste" },
            { text: "Duplicate", action: () => editor.duplicateSelected() },
            { item: "Separator" },
            { text: "Delete", action: () => editor.removeSelected() },
        ]).catch((e) => editor.showError(e));
    }

    function handlePointerMove(e: PointerEvent) {
        pointer = toPixels(e);
        if (!gesture) return;

        const position = toGrid(pointer);
        switch (gesture.type) {
            case "pan":
                editor.viewport.offset = sub(pointer, gesture.grab);
                break;
            case "marquee":
                gesture = { ...gesture, end: position };
                break;
            case "move": {
                const offset = round(sub(position, gesture.start));
                const delta = keepOnCanvas(offset, editor.selectedMin);
                if (!equal(delta, gesture.delta)) gesture = { ...gesture, delta };
                break;
            }
            case "wire": {
                const end = round(position);
                if (equal(end, gesture.end)) break;
                // WebKit doesn't always send pointerover events while the pointer is captured
                hovered = null;
                const before = sub(gesture.end, gesture.start);
                const after = sub(end, gesture.start);
                // Whether the pointer left or crossed the line straight through the start
                const fromVertical = before.x * after.x <= 0;
                const fromHorizontal = before.y * after.y <= 0;
                let { horizontalFirst } = gesture;
                if (fromVertical && fromHorizontal) {
                    horizontalFirst = Math.abs(after.x) >= Math.abs(after.y);
                } else if (fromVertical || fromHorizontal) {
                    horizontalFirst = fromHorizontal;
                }
                gesture = { ...gesture, end, horizontalFirst };
                break;
            }
        }
    }

    function handlePointerUp(e: PointerEvent) {
        if (editor.dragging && placingOffset) {
            editor.dragging = false;
            commitFocused();
            editor.place(placingOffset, e.shiftKey);
            return;
        }
        const finished = gesture;
        gesture = null;
        switch (finished?.type) {
            case "marquee": {
                const area = boundsOf(finished.start, finished.end);
                // Ignore clicks which moved slightly
                const size = sub(area.max, area.min);
                if (Math.max(size.x, size.y) * cell < DRAG_THRESHOLD) break;
                for (const component of editor.view.components) {
                    if (intersects(area, editor.displayBounds(component))) {
                        editor.viewport.components.add(component.id);
                    }
                }
                for (const { segment } of editor.view.wires) {
                    if (intersects(area, boundsOf(segment.start, segment.end))) {
                        editor.viewport.wires.add(wireId(segment));
                    }
                }
                break;
            }
            case "move":
                editor.moveSelected(finished.delta);
                break;
            case "wire":
                if (!equal(finished.start, finished.end)) {
                    editor.addWires(
                        wirePath(finished.start, finished.end, finished.horizontalFirst),
                    );
                } else if ("wire" in finished.from) {
                    if (!finished.additive) editor.viewport.clearSelection();
                    editor.viewport.wires.add(finished.from.wire);
                } else {
                    selectComponent(finished.from.component, finished.additive);
                }
                break;
        }
    }

    function handleWheel(e: WheelEvent) {
        e.preventDefault();
        if (e.ctrlKey || e.metaKey) {
            const isTrackpad =
                Math.abs(e.deltaY) < 50 && e.deltaMode === WheelEvent.DOM_DELTA_PIXEL;
            zoomBy(e.deltaY * (isTrackpad ? -0.03 : -0.002), toPixels(e));
        } else {
            editor.viewport.offset = { x: offset.x - e.deltaX, y: offset.y - e.deltaY };
        }
    }

    const arrows: Record<string, Orientation> = {
        ArrowUp: "North",
        ArrowDown: "South",
        ArrowLeft: "West",
        ArrowRight: "East",
    };

    const zoomIn = () => zoomBy(1, pointer ?? undefined);
    const zoomOut = () => zoomBy(-1, pointer ?? undefined);
    const zoomReset = () => zoomTo(0, pointer ?? undefined);
    function zoomFit() {
        const items = container.querySelectorAll<SVGGElement>("[data-component], [data-wire]");
        if (items.length === 0) return;
        const boxes = [...items].map((item) => item.getBBox());
        zoomToFit({
            min: minPoint(boxes),
            max: maxPoint(boxes.map((b) => ({ x: b.x + b.width, y: b.y + b.height }))),
        });
    }

    // `gesture` is checked here since shortcuts can still be used while dragging
    function handleHistory(action: "undo" | "redo") {
        if (isTextField(document.activeElement)) document.execCommand(action);
        else if (!gesture) editor[action]();
    }
    function handleDuplicate() {
        if (gesture || !editor.canEditSelection) return;
        commitFocused();
        editor.duplicateSelected();
    }
    function handleDelete() {
        // This is deprecated, but nothing else can delete text in a way that can be undone
        if (isTextField(document.activeElement)) document.execCommand("delete");
        else if (!gesture && editor.canEditSelection) editor.removeSelected();
    }
    function handleSelectAll() {
        if (isTextField(document.activeElement)) document.activeElement.select();
        else if (!gesture && editor.canSelectAll) editor.selectAll();
    }
    function handleEditLabel() {
        if (gesture || !editor.editable) return;
        commitFocused();
        editingId = editor.editable.id;
    }
    function handleFlip() {
        if (gesture) return;
        commitFocused();
        editor.flip();
    }
    function handleOrient(orientation: Orientation) {
        if (gesture) return;
        commitFocused();
        editor.orient(orientation);
    }
    function handleNudge(direction: Orientation) {
        if (gesture) return;
        commitFocused();
        nudge(direction);
        finishNudge();
    }
    onMount(() =>
        onMenu({
            undo: () => handleHistory("undo"),
            redo: () => handleHistory("redo"),
            duplicate: handleDuplicate,
            delete: handleDelete,
            "select-all": handleSelectAll,
            "edit-label": handleEditLabel,
            flip: handleFlip,
            "orient-north": () => handleOrient("North"),
            "orient-south": () => handleOrient("South"),
            "orient-west": () => handleOrient("West"),
            "orient-east": () => handleOrient("East"),
            "nudge-north": () => handleNudge("North"),
            "nudge-south": () => handleNudge("South"),
            "nudge-west": () => handleNudge("West"),
            "nudge-east": () => handleNudge("East"),
            "zoom-in": zoomIn,
            "zoom-out": zoomOut,
            "zoom-reset": zoomReset,
            "zoom-fit": zoomFit,
        }),
    );

    /** Returns whether anything was copied. */
    function handleCopy(e: ClipboardEvent) {
        if (isTextField(e.target) || gesture) return false;
        const text = editor.copySelected();
        if (text === null) return false;
        e.preventDefault();
        e.clipboardData?.setData("text/plain", text);
        return true;
    }
    function handleCut(e: ClipboardEvent) {
        if (!editor.placing && handleCopy(e)) editor.removeSelected();
    }
    function handlePaste(e: ClipboardEvent) {
        if (isTextField(e.target) || gesture) return;
        e.preventDefault();
        editor.paste(e.clipboardData?.getData("text/plain") ?? "");
    }

    /** Moves the selection once at the end so that it doesn't merge with wires along the way. */
    function nudge(direction: Orientation) {
        if (!editor.canEditSelection) return;
        const moved = add(delta ?? { x: 0, y: 0 }, directions[direction]);
        gesture = { type: "nudge", delta: keepOnCanvas(moved, editor.selectedMin) };
    }
    function finishNudge() {
        if (gesture?.type !== "nudge") return;
        const { delta } = gesture;
        gesture = null;
        editor.moveSelected(delta);
    }

    function handleKeyDown(e: KeyboardEvent) {
        if (e.metaKey || e.ctrlKey) {
            finishNudge();
            // The native menu has its own shortcuts for the rest
            if (e.key === "+") {
                e.preventDefault();
                zoomIn();
            } else if (e.key.toLowerCase() === "y" && (isMac ? e.metaKey : e.ctrlKey)) {
                e.preventDefault();
                handleHistory("redo");
            }
            return;
        }
        if (e.altKey || e.defaultPrevented || isTextField(e.target)) return;

        if (e.key === "Escape") {
            if (gesture) gesture = null;
            else if (editor.placing) editor.placing = null;
            else if (inspected) inspected = null;
            else editor.viewport.clearSelection();
        } else if (gesture && gesture.type !== "nudge") {
            return;
        } else if (e.key in arrows && e.shiftKey && !editor.placing) {
            // Shift can also be held to keep placing, where arrows orient instead
            if (e.target instanceof HTMLInputElement && e.target.type === "radio") return;
            e.preventDefault();
            nudge(arrows[e.key]);
        } else if (gesture) {
            return;
        } else if (e.key === "Enter") {
            // Buttons are pressed with enter, and holding it would also affect the text
            if (e.repeat || e.target instanceof HTMLButtonElement) return;
            const { editable } = editor;
            if (!editable) return;
            e.preventDefault();
            editingId = editable.id;
        } else if (e.key === "Backspace" || e.key === "Delete") {
            if (editor.canEditSelection) editor.removeSelected();
        } else if (e.key in arrows) {
            if (e.target instanceof HTMLInputElement && e.target.type === "radio") return;
            e.preventDefault();
            editor.orient(arrows[e.key]);
        } else if (e.key.toLowerCase() === "h") {
            editor.flip();
        }
    }
</script>

<svelte:window
    onkeydown={handleKeyDown}
    onkeyup={(e) => e.key === "Shift" && finishNudge()}
    onpointerdowncapture={finishNudge}
    oncopy={handleCopy}
    oncut={handleCut}
    onpaste={handlePaste}
    onkeydowncapture={(e) => (shift = e.shiftKey)}
    onkeyupcapture={(e) => (shift = e.shiftKey)}
    onpointermovecapture={(e) => (shift = e.shiftKey)}
    onblur={() => {
        shift = false;
        finishNudge();
    }}
/>

{#snippet tooltip(testId: string, content: string, position: Point)}
    {const x = $derived(offset.x + (position.x + 0.5) * cell)}
    {const y = $derived(offset.y + (position.y + 0.5) * cell)}
    {const gap = $derived((DOT_RADIUS + 2) * scale + 3)}
    {const width = $derived(`(${content.length}ch + 1rem)`)}
    <div
        data-testid={testId}
        class="pointer-events-none absolute border border-tooltip-border bg-tooltip-background py-0.5 text-center font-mono text-xs whitespace-nowrap text-tooltip-foreground"
        style:width="calc{width}"
        style:left="clamp(0.25rem, {x}px - {width} / 2, 100% - {width} - 0.25rem)"
        style:bottom="clamp(0.25rem, 100% - {y - gap}px, 100% - 1.75rem)"
    >
        {content}
    </div>
{/snippet}

{#snippet line({ start, end }: Segment, stroke: string, width: number)}
    <line
        x1={start.x * GRID_SIZE}
        y1={start.y * GRID_SIZE}
        x2={end.x * GRID_SIZE}
        y2={end.y * GRID_SIZE}
        {stroke}
        stroke-width={width}
        stroke-linecap="round"
    />
{/snippet}

{#snippet label(content: string, location: Orientation, bounds: Bounds)}
    {const { x, y } = $derived(labelAnchor(location, bounds))}
    <text
        {x}
        {y}
        text-anchor={{ North: "middle", South: "middle", East: "start", West: "end" }[location]}
        class={[
            "pointer-events-none fill-foreground font-mono text-xs whitespace-pre select-none",
            {
                North: "",
                South: "translate-y-[1cap]",
                East: "translate-y-[0.5cap]",
                West: "translate-y-[0.5cap]",
            }[location],
        ]}
    >
        {content}
    </text>
{/snippet}

{#snippet body(
    { spec, ports, input }: Pick<ComponentView, "spec" | "ports" | "input">,
    bounds: Bounds,
    editing = false,
)}
    <g transform="translate({bounds.min.x * GRID_SIZE} {bounds.min.y * GRID_SIZE})">
        <ComponentShape
            props={spec.props}
            label={spec.label}
            {bounds}
            value={input ?? (ports[0] && editor.signalOf(ports[0]).value)}
            {editing}
        />
    </g>
    {#if spec.label && !isLabelInside(spec.props)}
        {@render label(spec.label, spec.labelLocation, bounds)}
    {/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
    bind:this={container}
    bind:clientWidth={editor.canvasSize.width}
    bind:clientHeight={editor.canvasSize.height}
    data-testid="canvas"
    class={[
        "relative min-h-0 flex-1 touch-none overflow-clip bg-canvas-background",
        gesture?.type === "pan" && "cursor-grabbing",
    ]}
    onpointerovercapture={() => (hovered = null)}
    onpointerdowncapture={handlePointerDownCapture}
    onpointerdown={handlePointerDown}
    onpointermove={handlePointerMove}
    onpointerup={handlePointerUp}
    onpointercancel={() => (gesture = null)}
    onpointerleave={() => (pointer = null)}
    ondblclick={handleDoubleClick}
    oncontextmenu={handleContextMenu}
    onwheel={handleWheel}
>
    <svg class="pointer-events-none absolute inset-0 size-full">
        <defs>
            <pattern
                id="grid"
                x={offset.x % cell}
                y={offset.y % cell}
                width={cell}
                height={cell}
                patternUnits="userSpaceOnUse"
            >
                <circle
                    cx={cell / 2}
                    cy={cell / 2}
                    r={0.5 * scale}
                    fill="var(--color-canvas-dots)"
                />
            </pattern>
        </defs>
        <rect width="100%" height="100%" fill="url(#grid)" />
    </svg>

    <svg class="pointer-events-none absolute inset-0 size-full">
        <!-- WebKit blurs SVGs scaled with CSS, so we scale the contents instead. -->
        <g
            class="pointer-events-auto"
            transform="translate({offset.x + cell / 2} {offset.y + cell / 2}) scale({scale})"
        >
            {#each editor.view.components as component (component.id)}
                {const { id } = $derived(component)}
                {const bounds = $derived(editor.displayBounds(component))}
                {const bits = $derived(toggleableBits(component).length)}
                <g
                    data-component={id}
                    class={[delta && editor.viewport.components.has(id) && "opacity-50"]}
                    onpointerdown={(e) => handleComponentDown(e, id)}
                    oncontextmenu={() => selectComponent(id, false)}
                >
                    <!-- rectangular hitbox -->
                    <rect
                        x={bounds.min.x * GRID_SIZE}
                        y={bounds.min.y * GRID_SIZE}
                        width={(bounds.max.x - bounds.min.x) * GRID_SIZE}
                        height={(bounds.max.y - bounds.min.y) * GRID_SIZE}
                        fill="transparent"
                    />
                    {@render body(component, bounds, id === editingId)}
                    {#each bitCells(bits, bounds.max.x - bounds.min.x) as cell, bit (bit)}
                        <rect
                            data-bit={bit}
                            x={(bounds.min.x + cell.x) * GRID_SIZE}
                            y={(bounds.min.y + cell.y) * GRID_SIZE}
                            width={cell.width * GRID_SIZE}
                            height={cell.height * GRID_SIZE}
                            fill="transparent"
                            class={[shift && !editor.placing && "cursor-pointer"]}
                            onpointerdown={(e) => handleBitDown(e, id, bit)}
                        />
                    {/each}
                </g>
            {/each}

            {#each editor.view.components as component (component.id)}
                {const { id } = $derived(component)}
                {const bounds = $derived(editor.displayBounds(component))}
                {const selected = $derived(editor.viewport.components.has(id))}
                {const moved = $derived(selected ? delta : null)}
                <g
                    transform={
                        moved
                            ? `translate(${moved.x * GRID_SIZE} ${moved.y * GRID_SIZE})`
                            : undefined
                    }
                >
                    {#if moved}{@render body(component, bounds)}{/if}
                    {#if selected}
                        <rect
                            x={bounds.min.x * GRID_SIZE}
                            y={bounds.min.y * GRID_SIZE}
                            width={(bounds.max.x - bounds.min.x) * GRID_SIZE}
                            height={(bounds.max.y - bounds.min.y) * GRID_SIZE}
                            fill="none"
                            stroke="var(--color-primary)"
                            stroke-width="2"
                            class="pointer-events-none"
                        />
                    {/if}
                </g>
            {/each}

            <!-- Ports are above every component so that neighboring components don't cover them. -->
            {#each editor.view.components as { id, ports } (id)}
                {const moved = $derived(editor.viewport.components.has(id) ? delta : null)}
                <g
                    transform={
                        moved
                            ? `translate(${moved.x * GRID_SIZE} ${moved.y * GRID_SIZE})`
                            : undefined
                    }
                >
                    {#each ports as port, i (i)}
                        {const { position } = $derived(port)}
                        <circle
                            cx={position.x * GRID_SIZE}
                            cy={position.y * GRID_SIZE}
                            r={DOT_RADIUS}
                            fill={signalColor(editor.signalOf(port))}
                            stroke="transparent"
                            stroke-width="4"
                            class={[shift && !editor.placing && "cursor-pointer"]}
                            onpointerdown={(e) => handlePortDown(e, id, position)}
                            oncontextmenu={() => selectComponent(id, false)}
                            onpointerover={() => (hovered = { port: position })}
                        />
                    {/each}
                </g>
            {/each}

            {#each editor.view.wires as wire (wireId(wire.segment))}
                {const { segment } = $derived(wire)}
                {const selected = $derived(editor.viewport.wires.has(wireId(segment)))}
                {const color = $derived(signalColor(editor.signalOf(wire)))}
                {const width = $derived(wire.mesh === inspectedItem?.mesh ? 4 : 2)}
                {const moved = $derived(selected ? delta : null)}
                <g
                    transform={
                        moved
                            ? `translate(${moved.x * GRID_SIZE} ${moved.y * GRID_SIZE})`
                            : undefined
                    }
                >
                    {#if selected}{@render line(segment, "var(--color-primary)", 5)}{/if}
                    {#if moved}{@render line(segment, color, width)}{/if}
                </g>
                <g
                    data-wire={wireId(segment)}
                    class={[moved && "opacity-50", shift && !editor.placing && "cursor-pointer"]}
                    onpointerdown={(e) => handleWireDown(e, segment)}
                    oncontextmenu={() => selectWire(wireId(segment))}
                    onpointerover={() => (hovered = { wire: wireId(segment) })}
                >
                    {@render line(segment, color, width)}
                    {@render line(segment, "transparent", 6)}
                    <!-- Larger hitboxes cover the hitboxes of wider ports & make wires easier to extend -->
                    {#each [segment.start, segment.end] as { x, y }, i (i)}
                        <circle
                            cx={x * GRID_SIZE}
                            cy={y * GRID_SIZE}
                            r={DOT_RADIUS + 2}
                            fill="transparent"
                        />
                    {/each}
                </g>
            {/each}

            <g class="pointer-events-none">
                {#each junctions(editor.view) as { position, mesh } (`${position.x},${position.y}`)}
                    <circle
                        cx={position.x * GRID_SIZE}
                        cy={position.y * GRID_SIZE}
                        r={DOT_RADIUS}
                        fill={signalColor(editor.signalOf({ mesh }))}
                    />
                {/each}

                {#each
                    issueLabels(editor.view, editor.meshes) as {
                        position,
                        issue,
                        text,
                    } (`${position.x},${position.y}`)
                }
                    {const width = $derived(text.length * 6 + 6)}
                    <g
                        data-testid="issue-label"
                        transform="translate({position.x * GRID_SIZE} {position.y * GRID_SIZE -
                        18})"
                    >
                        <rect
                            x={-width / 2}
                            y={-7}
                            {width}
                            height={14}
                            rx={3}
                            fill={signalColor({ value: "", issue })}
                        />
                        <text
                            text-anchor="middle"
                            class="translate-y-[0.5cap] fill-black font-mono text-xxs select-none"
                        >
                            {text}
                        </text>
                    </g>
                {/each}

                {#if hoverPoint}
                    <circle
                        data-testid="hover-point"
                        cx={hoverPoint.x * GRID_SIZE}
                        cy={hoverPoint.y * GRID_SIZE}
                        r={DOT_RADIUS + 1}
                        fill="none"
                        stroke="var(--color-port)"
                        stroke-width="2"
                    />
                {/if}

                {#each newWires as wire, i (i)}
                    {@render line(wire, "var(--color-foreground)", 2)}
                {/each}

                {#if editor.placing && placingOffset}
                    <g
                        data-testid="placing"
                        opacity="0.5"
                        transform="translate({placingOffset.x * GRID_SIZE} {placingOffset.y *
                        GRID_SIZE})"
                    >
                        {#each placingComponents as component, i (i)}
                            {@render body(component, component.bounds)}
                        {/each}
                        {#each placingComponents.flatMap((c) => c.ports) as { position }, i (i)}
                            <circle
                                cx={position.x * GRID_SIZE}
                                cy={position.y * GRID_SIZE}
                                r={DOT_RADIUS}
                                fill="var(--color-port)"
                            />
                        {/each}
                        {#each editor.placing.wires as wire, i (i)}
                            {@render line(wire, "var(--color-foreground)", 2)}
                        {/each}
                    </g>
                {/if}

                {#if marquee}
                    <rect
                        x={marquee.min.x * GRID_SIZE}
                        y={marquee.min.y * GRID_SIZE}
                        width={(marquee.max.x - marquee.min.x) * GRID_SIZE}
                        height={(marquee.max.y - marquee.min.y) * GRID_SIZE}
                        stroke="var(--color-primary)"
                        fill="var(--color-primary)"
                        fill-opacity="0.1"
                        vector-effect="non-scaling-stroke"
                    />
                {/if}
            </g>
        </g>
    </svg>

    {#if editing}
        {const { id, spec, bounds } = $derived(editing)}
        {const { props, label } = $derived(spec)}
        {const height = $derived(bounds.max.y - bounds.min.y)}
        <!-- The text itself is in the svg so only the caret and selection are visible -->
        {const area = $derived(`
            left: ${offset.x + (bounds.min.x + 0.5) * cell}px;
            top: ${offset.y + (bounds.min.y + 0.5) * cell}px;
            width: ${(bounds.max.x - bounds.min.x) * cell}px;
            height: ${height * cell}px;
            font-size: ${12 * scale}px;
        `)}
        {#if props.type === "Text"}
            {const lines = $derived(label.split("\n").length)}
            <LiveTextarea
                aria-label="Edit text"
                value={label}
                oncommit={setLabel}
                spellcheck={false}
                class="absolute resize-none overflow-hidden font-mono whitespace-pre text-transparent caret-foreground outline-none selection:bg-primary/30 selection:text-transparent"
                style="
                    {area}
                    padding-top: {((height - lines * LINE_HEIGHT) / 2) * cell}px;
                    line-height: {LINE_HEIGHT * cell}px;
                    text-align: {props.alignment.toLowerCase()};
                "
                onpointerdown={(e) => e.stopPropagation()}
                onkeydown={(e) => {
                    if (e.isComposing || (e.key === "Enter" && e.shiftKey)) return;
                    if (e.key !== "Enter" && e.key !== "Escape") return;
                    e.preventDefault();
                    // The enter that started this could still be held
                    if (!e.repeat) e.currentTarget.blur();
                }}
                onblur={() => (editingId = null)}
                {@attach (field) => {
                    field.focus();
                    field.setSelectionRange(0, field.value.length);
                }}
            />
        {:else if props.type === "Tunnel"}
            {const tip = { North: "top", East: "right", South: "bottom", West: "left" }}
            <div class="contents" onpointerdown={(e) => e.stopPropagation()}>
                <Combobox
                    aria-label="Edit name"
                    value={label}
                    options={editor.otherTunnelNames(id)}
                    oncommit={setLabel}
                    class="absolute text-center font-mono text-transparent caret-black outline-none selection:bg-primary/30 selection:text-transparent"
                    style="{area} padding-{tip[props.orientation]}: {cell / 2}px;"
                    oninput={(e) => setLabel(e.currentTarget.value)}
                    onblur={() => (editingId = null)}
                    {@attach (field) => field.focus()}
                />
            </div>
        {:else}
            {const { x, y } = $derived(
                labelAnchor(spec.labelLocation, editor.displayBounds(editing)),
            )}
            <div
                class={[
                    "absolute font-mono",
                    {
                        North: "-translate-x-1/2 translate-y-[calc(-50%-0.5cap)] text-center",
                        South: "-translate-x-1/2 translate-y-[calc(-50%+0.5cap)] text-center",
                        East: "-translate-y-1/2 text-left",
                        West: "-translate-x-full -translate-y-1/2 text-right",
                    }[spec.labelLocation],
                ]}
                style:left="{offset.x + cell / 2 + x * scale}px"
                style:top="{offset.y + cell / 2 + y * scale}px"
                style:font-size="{12 * scale}px"
                onpointerdown={(e) => e.stopPropagation()}
            >
                <!-- This sizes the field to its text. The space keeps it from collapsing when empty. -->
                <span class="invisible whitespace-pre">{label || " "}</span>
                <input
                    type="text"
                    aria-label="Edit label"
                    value={label}
                    autocomplete="off"
                    spellcheck={false}
                    class="absolute inset-y-0 left-[-1ch] w-[calc(100%+2ch)] px-[1ch] [text-align:inherit] text-transparent caret-foreground outline-none selection:bg-primary/30 selection:text-transparent"
                    oninput={(e) => setLabel(e.currentTarget.value)}
                    onkeydown={(e) => {
                        if (e.isComposing || e.repeat) return;
                        if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur();
                    }}
                    onblur={() => {
                        if (label !== label.trim()) setLabel(label.trim());
                        editingId = null;
                    }}
                    {@attach (field) => field.select()}
                />
            </div>
        {/if}
    {/if}

    {#if inspected && inspectedValue}
        {@render tooltip("inspected-value", inspectedValue, inspected.position)}
    {/if}
    {#if namedPort?.name}
        {@render tooltip("port-name", namedPort.name, namedPort.position)}
    {/if}
</div>
