import { open, save } from "@tauri-apps/plugin-dialog";
import { readTextFile, writeTextFile } from "@tauri-apps/plugin-fs";

const filters = [{ name: "CircuitSim", extensions: ["sim"] }];

export type OpenedFile = { text: string; path: string };

export async function openFile(): Promise<OpenedFile | null> {
    const path = await open({ filters });
    return path === null ? null : { path, text: await readTextFile(path) };
}

/**
 * Saves a file. The user selects a path if `path` is null or `choosePath` is set.
 * Returns the saved path or null if cancelled.
 */
export async function saveFile(
    text: string,
    path: string | null,
    choosePath = false,
): Promise<string | null> {
    if (path === null || choosePath) {
        path = await save({ filters, defaultPath: path ?? "circuit.sim" });
    }
    if (path !== null) await writeTextFile(path, text);
    return path;
}
