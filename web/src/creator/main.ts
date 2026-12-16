import "../shared/tokens.css";
import { mount } from "svelte";
import { installMockInvokeIfNeeded } from "../shared/tauri";
import { bootTheme, watchThemeChanges } from "../shared/theme";
import App from "./App.svelte";
import "./creator.css";

installMockInvokeIfNeeded();
document.body.classList.add("creator-body");
void bootTheme().then(() => watchThemeChanges());

const target = document.getElementById("app");
if (target) {
  mount(App, { target });
}
