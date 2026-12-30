import { mount } from "svelte";
import "../lib/app.css";
import MapWindow from "./MapWindow.svelte";

const target = document.getElementById("app");
if (!target) throw new Error("#app missing");
export default mount(MapWindow, { target });
