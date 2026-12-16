import "../shared/tokens.css";
import { mount } from "svelte";
import { installMockInvokeIfNeeded } from "../shared/tauri";
import App from "./App.svelte";

installMockInvokeIfNeeded();
document.body.classList.add("wizard-body");
const target = document.getElementById("app");
if (target) {
  mount(App, { target });
}
