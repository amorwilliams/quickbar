import "../shared/tokens.css";
import { mount } from "svelte";
import App from "./App.svelte";

document.body.classList.add("settings-body");
const target = document.getElementById("app");
if (target) {
  mount(App, { target });
}
