import { open, save } from "@tauri-apps/plugin-dialog";
import { readTextFile, writeTextFile } from "@tauri-apps/plugin-fs";

const filters = [{ name: "CircuitSim", extensions: ["sim"] }];

export type OpenedFile = { text: string; path: string };

export async function openFile(): Promise<OpenedFile | null> {
    const path = await open({ filters });
    return path === null ? null : { path, text: await readTextFile(path) };
}

/** Saves a file. If `path` is null, the user selects a path. Returns the saved path or null if cancelled. */
export async function saveFile(text: string, path: string | null): Promise<string | null> {
    path ??= await save({ filters, defaultPath: "circuit.sim" });
    if (path !== null) await writeTextFile(path, text);
    return path;
}
