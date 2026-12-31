import "@fontsource/jetbrains-mono/400.css";
import init from "circuitsim-wasm";
import { mount } from "svelte";
import "./app.css";
import { settings } from "./lib/settings.svelte";

await settings.setInterfaceScale(settings.interfaceScale).catch(console.error);

// App assumes initialized WASM
await init();
const { default: App } = await import("./App.svelte");

mount(App, { target: document.getElementById("app")! });
