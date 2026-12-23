import { createRoot } from "react-dom/client";
import { CrashScreen } from "../../../src/components/CrashScreen";
import { App } from "./App";
import "./styles.css";

if ("serviceWorker" in navigator) void navigator.serviceWorker.register("/sw.js");

const crash = { title: "L'affichage s'est interrompu", text: "Ton ordinateur continue de travailler.", reload: "Recharger" };

createRoot(document.getElementById("app")!).render(
  <CrashScreen words={() => crash}>
    <App />
  </CrashScreen>,
);
