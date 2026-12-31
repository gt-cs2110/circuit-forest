import { getCurrentWebview } from "@tauri-apps/api/webview";

export const themes = {
    light: "Light",
    "light-contrast": "Light · High Contrast",
    dark: "Dark",
    "dark-contrast": "Dark · High Contrast",
};
export type Theme = keyof typeof themes;

export type Side = "left" | "right";

export const interfaceScales = [90, 100, 110, 125, 150, 200];

function loadTheme(): Theme {
    const theme = localStorage.getItem("theme") ?? "";
    return Object.hasOwn(themes, theme) ? (theme as Theme) : "light";
}
function loadInterfaceScale() {
    const scale = Number(localStorage.getItem("interface-scale"));
    return interfaceScales.includes(scale) ? scale : 100;
}
function loadSidebarWidth(side: Side) {
    return Number(localStorage.getItem(`${side}-sidebar-width`)) || 288;
}

class Settings {
    #theme = $state(loadTheme());
    #interfaceScale = $state(loadInterfaceScale());
    #signedDecimals = $state(localStorage.getItem("signed-decimals") === "true");
    #sidebarWidths = $state.deep({
        left: loadSidebarWidth("left"),
        right: loadSidebarWidth("right"),
    });

    constructor() {
        document.documentElement.dataset.theme = this.#theme;
    }

    get theme() {
        return this.#theme;
    }
    set theme(theme: Theme) {
        this.#theme = theme;
        localStorage.setItem("theme", theme);
        const update = () => (document.documentElement.dataset.theme = theme);
        // Older versions of WebKit don't have view transitions.
        if ("startViewTransition" in document) document.startViewTransition(update);
        else update();
    }

    get interfaceScale() {
        return this.#interfaceScale;
    }
    async setInterfaceScale(percent: number) {
        await getCurrentWebview().setZoom(percent / 100);
        this.#interfaceScale = percent;
        localStorage.setItem("interface-scale", percent.toString());
    }

    /** Whether decimal values are displayed and entered in two's complement. */
    get signedDecimals() {
        return this.#signedDecimals;
    }
    set signedDecimals(signed: boolean) {
        this.#signedDecimals = signed;
        localStorage.setItem("signed-decimals", signed.toString());
    }

    get sidebarWidths(): Readonly<Record<Side, number>> {
        return this.#sidebarWidths;
    }
    setSidebarWidth(side: Side, width: number) {
        this.#sidebarWidths[side] = width;
        localStorage.setItem(`${side}-sidebar-width`, width.toString());
    }
}

export const settings = new Settings();
