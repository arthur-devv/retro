import { createRoot } from "react-dom/client";
import { App } from "./App";
import { listenToKeyboard, pressFromPad } from "./keys";
import { connect } from "./store";
import "./index.css";

listenToKeyboard();
addEventListener("contextmenu", (event) => event.preventDefault());
connect(pressFromPad);
createRoot(document.getElementById("root")!).render(<App />);
