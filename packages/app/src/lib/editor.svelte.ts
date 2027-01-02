import {
    Project,
    componentShape,
    type Bounds,
    type CircuitId,
    type CircuitInfo,
    type CircuitView,
    type ComponentId,
    type ComponentProps,
    type ComponentSpec,
    type ComponentView,
    type Handedness,
    type Items,
    type MeshId,
    type Meshes,
    type NewItems,
    type Orientation,
    type Point,
    type Segment,
} from "circuitsim-wasm";
import { confirm, message } from "@tauri-apps/plugin-dialog";
import { SvelteSet } from "svelte/reactivity";
import { probeBounds, toggleableBits, type Signal } from "./display";
import { openFile, saveFile } from "./files";
import { isTextField } from "./focus";
import { add, keepOnCanvas, minPoint, wireId, type WireId } from "./geometry";
import { getBitsize, withBitsize } from "./palette";

const floating: Signal = { value: "", issue: undefined };

const opposite: Record<Handedness, Handedness> = { TopLeft: "DownRight", DownRight: "TopLeft" };

/** Pushes a component away from the edges of the canvas if it doesn't fit. */
function pushOntoCanvas(spec: ComponentSpec): ComponentSpec {
    const { bounds, ports } = componentShape(spec.props, spec.label);
    return { ...spec, origin: keepOnCanvas(spec.origin, minPoint([bounds.min, ...ports])) };
}

/** Per subcircuit, selection and offset information. */
class Viewport {
    readonly components = new SvelteSet<ComponentId>();
    readonly wires = new SvelteSet<WireId>();
    #offset = $state.raw<Point>({ x: 0, y: 0 });

    get offset() {
        return this.#offset;
    }
    set offset({ x, y }: Point) {
        this.#offset = { x: Math.min(x, 0), y: Math.min(y, 0) };
    }

    clearSelection() {
        this.components.clear();
        this.wires.clear();
    }
}

/**
 * The state of the editor.
 *
 * Note: All objects are views through the Rust `Project` and shouldn't be kept around or mutated.
 */
class Editor {
    #project: Project;
    #viewports = new Map<CircuitId, Viewport>();
    #path = $state<string | null>(null);
    #revision = $state<bigint>();
    #savedRevision = $state<bigint>();
    /** Whether something is typed in a field which is still focused. */
    #uncommitted = $state(false);
    #leaving = false;
    #errorTimeout: ReturnType<typeof setTimeout> | undefined;

    fileName = $derived(this.#path?.split(/[\\/]/).at(-1) ?? "Untitled");
    circuits = $state.raw<CircuitInfo[]>([]);
    circuit = $state.raw<CircuitInfo>()!;
    view = $state.raw<CircuitView>({ components: [], wires: [] });
    meshes = $state.raw<Meshes>(new Map());
    viewport = $state.raw(new Viewport());
    isEmpty = $derived(this.view.components.length + this.view.wires.length === 0);
    hasMultipleCircuits = $derived(this.circuits.length > 1);

    /** The components and wires being placed, either from the palette or by pasting. */
    placing = $state.raw<NewItems | null>(null);
    /** Whether what's being placed is being dragged, so it's placed when the pointer is released. */
    dragging = false;
    defaultBitsize = $state(1);
    zoomLevel = $state(0);
    canvasSize = $state.deep({ width: 0, height: 0 });
    dirty = $derived(this.#uncommitted || this.#revision !== this.#savedRevision);
    error = $state<string | null>(null);

    selectedComponents = $derived(
        this.view.components.filter((c) => this.viewport.components.has(c.id)),
    );
    selectedWires = $derived(
        this.view.wires.map((w) => w.segment).filter((s) => this.viewport.wires.has(wireId(s))),
    );
    hasSelection = $derived(this.selectedComponents.length + this.selectedWires.length > 0);
    /** What's being placed, or the selection if nothing is. */
    activeSpecs = $derived(this.placing?.components ?? this.selectedComponents.map((c) => c.spec));

    // What can be done right now, which the menu bar also shows
    canUndo = $state(false);
    canRedo = $state(false);
    canEditSelection = $derived(this.hasSelection && !this.placing);
    canSelectAll = $derived(!this.isEmpty && !this.placing);
    canOrient = $derived(this.activeSpecs.some((s) => "orientation" in s.props));
    canFlip = $derived(this.activeSpecs.some((s) => "handedness" in s.props));
    /** The component whose label can be edited, which has to be the only thing selected. */
    editable = $derived(
        this.canEditSelection &&
            this.selectedComponents.length === 1 &&
            this.selectedWires.length === 0
            ? this.selectedComponents[0]
            : undefined,
    );

    selectedMin = $derived(
        minPoint([
            ...this.selectedComponents.flatMap(({ bounds, ports }) => [
                bounds.min,
                ...ports.map((p) => p.position),
            ]),
            ...this.selectedWires.map((wire) => wire.start),
        ]),
    );

    constructor() {
        this.#project = new Project();
        const circuit = this.#project.addCircuit();
        this.#project.clearHistory();
        this.show(circuit);
        this.#savedRevision = this.#revision;
    }

    // SIMULATION

    /** Gets the value of a port or wire. Ports which can't connect to anything are floating. */
    signalOf({ mesh }: { mesh: MeshId | undefined }): Signal {
        return (mesh && this.meshes.get(mesh)) ?? floating;
    }
    /**
     * Gets the bounds a component is displayed with.
     *
     * Probes take up the same space in the backend for any value, so this fits them to their value.
     */
    displayBounds({
        spec: { props },
        bounds,
        ports,
    }: Pick<ComponentView, "spec" | "bounds" | "ports">): Bounds {
        if (props.type !== "Probe") return bounds;
        const [port] = ports;
        return probeBounds(port.position, props.orientation, this.signalOf(port).value);
    }

    /** Gets the names of every tunnel besides this one. */
    otherTunnelNames(id: ComponentId) {
        const names = this.view.components
            .filter((c) => c.id !== id && c.spec.props.type === "Tunnel")
            .map((c) => c.spec.label.trim())
            .filter((name) => name !== "");
        return [...new Set(names)].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
    }

    // CIRCUITS

    /** Switches to a circuit and gets its latest state. */
    show(id: CircuitId) {
        let viewport = this.#viewports.get(id);
        if (!viewport) {
            viewport = new Viewport();
            this.#viewports.set(id, viewport);
        }

        this.circuits = this.#project.circuits();
        this.circuit = this.circuits.find((c) => c.id === id)!;
        this.view = this.#project.view(id);
        this.meshes = this.#project.simulate(id);
        this.viewport = viewport;
        this.#updateHistory();

        // Undoing can remove components which are still selected.
        const components = new Set(this.view.components.map((c) => c.id));
        for (const component of viewport.components) {
            if (!components.has(component)) viewport.components.delete(component);
        }
        // Edits can merge or split wires, so some of the selected ones may no longer exist.
        const wires = new Set(this.view.wires.map((w) => wireId(w.segment)));
        for (const wire of viewport.wires) {
            if (!wires.has(wire)) viewport.wires.delete(wire);
        }
    }

    /** Switches to the circuit some number of tabs away, wrapping around at the ends. */
    showAdjacent(step: number) {
        const index = this.circuits.findIndex((c) => c.id === this.circuit.id);
        this.show(this.circuits.at((index + step) % this.circuits.length)!.id);
    }
    addCircuit() {
        this.#edit(() => this.show(this.#project.addCircuit()));
    }
    renameCircuit(id: CircuitId, name: string) {
        return this.#edit(() => this.#project.renameCircuit(id, name));
    }
    duplicateCircuit({ id, name }: CircuitInfo) {
        const names = new Set(this.circuits.map((c) => c.name));
        let copyName = `${name} Copy`;
        for (let n = 2; names.has(copyName); n++) copyName = `${name} Copy ${n}`;

        const index = this.circuits.findIndex((c) => c.id === id);
        this.#edit(() => {
            const { components, wires } = this.#project.view(id);
            const copy = this.#project.addCircuit();
            this.#project.renameCircuit(copy, copyName);
            this.#project.moveCircuit(copy, index + 1);
            this.#project.addItems(copy, {
                components: components.map((c) => c.spec),
                wires: wires.map((w) => w.segment),
            });
            this.show(copy);
        });
    }
    moveCircuit(id: CircuitId, index: number) {
        if (this.circuits[index]?.id === id) return;
        this.#edit(() => this.#project.moveCircuit(id, index));
    }
    async removeCircuit({ id, name }: CircuitInfo) {
        const { components, wires } = this.#project.view(id);
        if (components.length + wires.length > 0 && !(await confirm(`Delete "${name}"?`))) return;

        const index = this.circuits.findIndex((c) => c.id === id);
        const next = this.circuits[index + 1] ?? this.circuits[index - 1];
        this.#edit(() => {
            this.#project.removeCircuit(id);
            this.#viewports.delete(id);
            if (this.circuit.id === id) this.show(next.id);
        });
    }

    // EDITS

    /** Runs an edit and refreshes the circuit, returning whether the edit succeeded. */
    #edit(edit: () => void) {
        try {
            edit();
        } catch (e) {
            this.showError(e);
            return false;
        }
        // Everything typed in a field is committed together when leaving it
        // Avoids a billion commits from happening while editing labels
        if (isTextField(document.activeElement)) this.#uncommitted = true;
        else this.commit();
        this.show(this.circuit.id);
        return true;
    }

    commit() {
        this.#project.commit();
        this.#uncommitted = false;
        this.#updateHistory();
    }
    #updateHistory() {
        this.canUndo = this.#project.canUndo();
        this.canRedo = this.#project.canRedo();
        this.#revision = this.#project.revision();
    }
    undo() {
        if (this.canUndo) this.#travel(() => this.#project.undo());
    }
    redo() {
        if (this.canRedo) this.#travel(() => this.#project.redo());
    }
    /** Runs an undo or redo and shows the circuit it changed. */
    #travel(run: () => CircuitId | undefined) {
        const index = this.circuits.findIndex((c) => c.id === this.circuit.id);
        const changed = run();

        // The current circuit might have been removed
        const circuits = this.#project.circuits();
        const current =
            circuits.find((c) => c.id === this.circuit.id) ??
            circuits[Math.min(index, circuits.length - 1)];
        this.show(changed ?? current.id);
    }

    get #selected(): Items {
        return { components: [...this.viewport.components], wires: this.selectedWires };
    }

    selectAll() {
        for (const { id } of this.view.components) this.viewport.components.add(id);
        for (const { segment } of this.view.wires) this.viewport.wires.add(wireId(segment));
    }

    /** Adds what's being placed, moved by an offset, and selects it. `keep` allows placing it again. */
    place(offset: Point, keep = false) {
        const { placing } = this;
        if (!placing) return;

        const wires = placing.wires.map(({ start, end }) => ({
            start: add(start, offset),
            end: add(end, offset),
        }));
        this.#edit(() => {
            const ids = this.#project.addItems(this.circuit.id, {
                components: placing.components.map((c) => ({
                    ...c,
                    origin: add(c.origin, offset),
                })),
                wires,
            });
            this.viewport.clearSelection();
            for (const id of ids) this.viewport.components.add(id);
            for (const wire of wires) this.viewport.wires.add(wireId(wire));
            if (!keep) this.placing = null;
        });
    }
    /** Starts placing a copy of the selection. */
    duplicateSelected() {
        if (!this.hasSelection) return;
        const components = this.selectedComponents.map((c) => c.spec);
        this.placing = { components, wires: this.selectedWires };
    }
    /** Converts the selection to text, or returns null if nothing is selected. */
    copySelected() {
        if (!this.hasSelection) return null;
        try {
            return this.#project.copyItems(this.circuit.id, this.#selected);
        } catch (e) {
            this.showError(e);
            return null;
        }
    }
    /** Starts placing copied items. */
    paste(text: string) {
        // Ignore text which was copied from somewhere else
        if (!text.trimStart().startsWith("{")) return;
        try {
            const items = this.#project.parseItems(text);
            if (items.components.length + items.wires.length > 0) this.placing = items;
        } catch (e) {
            this.showError(e);
        }
    }
    addWires(wires: Segment[]) {
        if (wires.length > 0) {
            this.#edit(() => this.#project.addWires(this.circuit.id, wires));
        }
    }
    moveSelected(delta: Point) {
        if (delta.x === 0 && delta.y === 0) return;

        const items = this.#selected;
        this.#edit(() => {
            this.#project.moveItems(this.circuit.id, items, delta);
            this.viewport.wires.clear();
            for (const { start, end } of items.wires) {
                this.viewport.wires.add(wireId({ start: add(start, delta), end: add(end, delta) }));
            }
        });
    }
    removeSelected() {
        if (!this.hasSelection) return;
        const items = this.#selected;
        this.#edit(() => {
            this.#project.removeItems(this.circuit.id, items);
            this.viewport.clearSelection();
        });
    }
    /** Updates every selected component, returning whether it succeeded. */
    updateSelected(update: (spec: ComponentSpec) => ComponentSpec) {
        const updates = this.selectedComponents.map(({ id, spec }) => ({
            id,
            spec: pushOntoCanvas(update(spec)),
        }));
        return this.#edit(() => this.#project.updateComponents(this.circuit.id, updates));
    }
    /** Flips a bit of a constant or input pin. */
    toggleBit(id: ComponentId, bit: number) {
        const component = this.view.components.find((c) => c.id === id);
        if (!component) return;
        const { spec } = component;
        const bits = toggleableBits(component);
        const value = bits.slice(0, bit) + (bits[bit] === "1" ? "0" : "1") + bits.slice(bit + 1);

        if (spec.props.type === "Constant") {
            const props = { ...spec.props, value };
            this.#edit(() =>
                this.#project.updateComponents(this.circuit.id, [{ id, spec: { ...spec, props } }]),
            );
        } else {
            // Input values aren't saved
            this.#project.setInput(this.circuit.id, id, value);
            this.show(this.circuit.id);
        }
    }
    updateSelectedProps(update: (props: ComponentProps) => ComponentProps) {
        return this.updateSelected((spec) => ({ ...spec, props: update(spec.props) }));
    }

    /** Updates the props of what's being placed, or of the selection if nothing is. */
    #updateActiveProps(update: (props: ComponentProps) => ComponentProps) {
        const { placing } = this;
        if (placing) {
            const components = placing.components.map((c) => ({ ...c, props: update(c.props) }));
            this.placing = { ...placing, components };
        } else if (this.selectedComponents.length > 0) {
            this.updateSelectedProps(update);
        }
    }
    orient(orientation: Orientation) {
        if (!this.canOrient) return;
        this.#updateActiveProps((p) => ("orientation" in p ? { ...p, orientation } : p));
    }
    flip() {
        const first = this.activeSpecs.map((c) => c.props).find((p) => "handedness" in p);
        if (!first) return;
        const handedness = opposite[first.handedness];
        this.#updateActiveProps((p) => ("handedness" in p ? { ...p, handedness } : p));
    }

    /** Starts placing a component, or stops if it is already being placed. */
    togglePlacing(props: ComponentProps) {
        if (this.isPlacing(props)) {
            this.placing = null;
            return;
        }
        const component: ComponentSpec = {
            origin: { x: 0, y: 0 },
            label: "",
            labelLocation: "North",
            props: withBitsize(props, Math.max(getBitsize(props) ?? 1, this.defaultBitsize)),
        };
        this.placing = { components: [component], wires: [] };
    }
    isPlacing(props: ComponentProps) {
        if (this.placing?.components.length !== 1 || this.placing.wires.length > 0) return false;
        const placing = this.placing.components[0].props;
        if (props.type === "Gate" && placing.type === "Gate") return props.kind === placing.kind;
        if (props.type === "Pin" && placing.type === "Pin") {
            return props.is_input === placing.is_input;
        }
        return props.type === placing.type;
    }

    // FILES

    /** Offers to save any changes before they're lost. Returns whether it's fine to continue. */
    async confirmLeave() {
        if (!this.dirty) return true;
        // Closing again shouldn't open another dialog
        if (this.#leaving) return false;
        this.#leaving = true;
        try {
            const buttons = { yes: "Save", no: "Don't Save", cancel: "Cancel" };
            const choice = await message("Save changes to this project?", {
                kind: "warning",
                buttons,
            });
            if (choice === buttons.no) return true;
            if (choice !== buttons.yes) return false;
            await this.save();
            // Saving can also be cancelled or fail
            return !this.dirty;
        } catch (e) {
            this.showError(e);
            return false;
        } finally {
            this.#leaving = false;
        }
    }
    async open() {
        try {
            if (!(await this.confirmLeave())) return;
            const file = await openFile();
            if (!file) return;

            const project = Project.fromSim(file.text);
            if (project.circuits().length === 0) project.addCircuit();
            project.clearHistory();

            this.#project.free();
            this.#project = project;
            this.#path = file.path;
            this.#viewports.clear();
            this.placing = null;
            this.show(project.circuits()[0].id);
            this.#savedRevision = this.#revision;
        } catch (e) {
            this.showError(e);
        }
    }
    /** Saves to the current file, or to one the user selects if there isn't one or `choosePath` is set. */
    async save(choosePath = false) {
        try {
            // This can change while the dialog is open
            const revision = this.#revision;
            const path = await saveFile(this.#project.toSim(), this.#path, choosePath);
            if (path === null) return;
            this.#path = path;
            this.#savedRevision = revision;
        } catch (e) {
            this.showError(e);
        }
    }

    showError(error: unknown) {
        const message = error instanceof Error ? error.message : String(error);
        this.error = message.charAt(0).toUpperCase() + message.slice(1);
        clearTimeout(this.#errorTimeout);
        this.#errorTimeout = setTimeout(() => (this.error = null), 4000);
    }
}

export const editor = new Editor();
