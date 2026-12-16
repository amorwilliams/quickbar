import "../shared/tokens.css";
import { mount } from "svelte";
import { bootTheme, watchThemeChanges } from "../shared/theme";
import {
  bootSpotlightOpacity,
  watchSpotlightOpacityChanges,
} from "../shared/spotlightOpacity";
import App from "./App.svelte";

document.body.classList.add("settings-body");
void bootTheme().then(() => watchThemeChanges());
void bootSpotlightOpacity().then(() => watchSpotlightOpacityChanges());

const target = document.getElementById("app");
if (target) {
  mount(App, { target });
}
