import "pretendard/dist/web/variable/pretendardvariable.css";
import "./tokens.css";
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { APP_NAME } from "$lib/app/name";

document.title = APP_NAME;

const target = document.getElementById("app");
if (!target) throw new Error("#app is missing");

if (import.meta.env.MODE === "mock" && location.search.includes("scene=components")) {
  const { default: Components } = await import("./screens/components/Screen.svelte");
  mount(Components, { target });
} else {
  mount(App, { target });
}
