import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

export type MenuAction = "open" | "save" | "zoom-reset" | "zoom-in" | "zoom-out";

/** Returns a clenaup function. */
export function onMenu(handlers: Partial<Record<MenuAction, () => void>>) {
    const unlisten = getCurrentWebviewWindow().listen<MenuAction>("menu", (e) =>
        handlers[e.payload]?.(),
    );
    return () => void unlisten.then((f) => f());
}
