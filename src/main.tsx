import React from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import { useSettingsStore } from "./stores/settings-store";
import type { AppLanguage } from "./lib/types";
import "./index.css";

async function start() {
  // Before the first render, so that the interface does not change language on screen.
  await invoke<AppLanguage>("system_language")
    .then(useSettingsStore.getState().setSystemLanguage)
    .catch(() => {});

  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>
  );
}

void start();
