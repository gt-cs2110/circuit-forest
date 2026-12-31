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
    type Orientation,
    type Point,
    type Segment,
} from "circuitsim-wasm";
import { confirm } from "@tauri-apps/plugin-dialog";
import { SvelteSet } from "svelte/reactivity";
import { probeBounds, toggleableBits, type Signal } from "./display";
import { openFile, saveFile } from "./files";
import { add, keepOnCanvas, minPoint, wireId, type WireId } from "./geometry";
import { withBitsize } from "./palette";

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
    #path: string | null = null;
    #errorTimeout: ReturnType<typeof setTimeout> | undefined;

    circuits = $state.raw<CircuitInfo[]>([]);
    circuit = $state.raw<CircuitInfo>()!;
    view = $state.raw<CircuitView>({ components: [], wires: [] });
    meshes = $state.raw<Meshes>(new Map());
    viewport = $state.raw(new Viewport());

    /** The component being placed. */
    placing = $state.raw<ComponentProps | null>(null);
    defaultBitsize = $state(1);
    zoomLevel = $state(0);
    canvasSize = $state.deep({ width: 0, height: 0 });
    dirty = $state(false);
    error = $state<string | null>(null);

    selectedComponents = $derived(
        this.view.components.filter((c) => this.viewport.components.has(c.id)),
    );
    selectedWires = $derived(
        this.view.wires.map((w) => w.segment).filter((s) => this.viewport.wires.has(wireId(s))),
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
        this.show(this.#project.addCircuit());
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
    displayBounds({ spec: { props }, bounds, ports }: ComponentView): Bounds {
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

        // Edits can merge or split wires, so some of the selected ones may no longer exist.
        const wires = new Set(this.view.wires.map((w) => wireId(w.segment)));
        for (const wire of viewport.wires) {
            if (!wires.has(wire)) viewport.wires.delete(wire);
        }
    }

    addCircuit() {
        this.#edit(() => this.show(this.#project.addCircuit()));
    }
    renameCircuit(name: string) {
        return this.#edit(() => this.#project.renameCircuit(this.circuit.id, name));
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
        this.dirty = true;
        this.show(this.circuit.id);
        return true;
    }

    get #selected(): Items {
        return { components: [...this.viewport.components], wires: this.selectedWires };
    }

    place(origin: Point) {
        const props = this.placing;
        if (!props) return;

        this.#edit(() => {
            const id = this.#project.addComponent(this.circuit.id, {
                origin,
                label: "",
                labelLocation: "North",
                props,
            });
            this.viewport.clearSelection();
            this.viewport.components.add(id);
            this.placing = null;
        });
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
        const items = this.#selected;
        if (items.components.length + items.wires.length === 0) return;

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
    /** Flips a bit of a constant. */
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
        }
    }
    updateSelectedProps(update: (props: ComponentProps) => ComponentProps) {
        return this.updateSelected((spec) => ({ ...spec, props: update(spec.props) }));
    }

    // While placing a component, these only affect that component and not the selection.
    orient(orientation: Orientation) {
        const { placing } = this;
        if (placing) {
            if ("orientation" in placing) this.placing = { ...placing, orientation };
        } else if (this.selectedComponents.length > 0) {
            this.updateSelectedProps((p) => ("orientation" in p ? { ...p, orientation } : p));
        }
    }
    flip() {
        const { placing } = this;
        if (placing) {
            if ("handedness" in placing) {
                this.placing = { ...placing, handedness: opposite[placing.handedness] };
            }
            return;
        }
        const first = this.selectedComponents
            .map((c) => c.spec.props)
            .find((p) => "handedness" in p);
        if (!first) return;
        const handedness = opposite[first.handedness];
        this.updateSelectedProps((p) => ("handedness" in p ? { ...p, handedness } : p));
    }

    /** Starts placing a component, or stops if it is already being placed. */
    togglePlacing(props: ComponentProps) {
        this.placing = this.isPlacing(props) ? null : withBitsize(props, this.defaultBitsize);
    }
    isPlacing(props: ComponentProps) {
        if (props.type === "Gate" && this.placing?.type === "Gate") {
            return props.kind === this.placing.kind;
        }
        return props.type === this.placing?.type;
    }

    // FILES

    async open() {
        try {
            if (this.dirty && !(await confirm("Discard unsaved changes?"))) return;
            const file = await openFile();
            if (!file) return;

            const project = Project.fromSim(file.text);
            if (project.circuits().length === 0) project.addCircuit();

            this.#project.free();
            this.#project = project;
            this.#path = file.path;
            this.#viewports.clear();
            this.placing = null;
            this.show(project.circuits()[0].id);
            this.dirty = false;
        } catch (e) {
            this.showError(e);
        }
    }
    async save() {
        try {
            const path = await saveFile(this.#project.toSim(), this.#path);
            if (path === null) return;
            this.#path = path;
            this.dirty = false;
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
