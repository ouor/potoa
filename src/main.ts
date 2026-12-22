import "pretendard/dist/web/variable/pretendardvariable.css";
import "./tokens.css";
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { APP_NAME } from "$lib/app/name";

document.title = APP_NAME;

const target = document.getElementById("app");
if (!target) throw new Error("#app is missing");
mount(App, { target });
