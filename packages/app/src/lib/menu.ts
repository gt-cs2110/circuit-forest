import { invoke } from "@tauri-apps/api/core";
import { Menu, type MenuOptions } from "@tauri-apps/api/menu";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { Orientation } from "circuitsim-wasm";

export type MenuAction =
    | `${"orient" | "nudge"}-${Lowercase<Orientation>}`
    | "edit-label"
    | "flip"
    | "open"
    | "save"
    | "save-as"
    | "undo"
    | "redo"
    | "duplicate"
    | "delete"
    | "select-all"
    | "search"
    | "new-circuit"
    | "duplicate-circuit"
    | "delete-circuit"
    | "next-circuit"
    | "previous-circuit"
    | "zoom-reset"
    | "zoom-in"
    | "zoom-out"
    | "zoom-fit";

/** Returns a clenaup function. */
export function onMenu(handlers: Partial<Record<MenuAction, () => void>>) {
    const unlisten = getCurrentWebviewWindow().listen<MenuAction>("menu", (e) =>
        handlers[e.payload]?.(),
    );
    return () => void unlisten.then((f) => f());
}

/** Sets which menu bar items can be used. This does nothing if the window isn't focused. */
export function setMenuEnabled(
    enabled: Partial<Record<MenuAction | "orient" | "nudge", boolean>>,
): Promise<void> {
    return invoke("set_menu_enabled", { enabled });
}

let contextMenu: Menu | undefined;

/** Opens a native menu at the pointer. */
export async function showContextMenu(items: NonNullable<MenuOptions["items"]>) {
    // Menus can still be open or running an action after `popup` resolves, so this closes the last one instead.
    const previous = contextMenu;
    contextMenu = await Menu.new({ items });
    await previous?.close();
    await contextMenu.popup();
}
