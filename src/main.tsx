import React from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { QweekApp } from "@/components/QweekApp";
import "./globals.css";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <QweekApp />
  </React.StrictMode>
);

// Reveal the native window only after the first styled frame is painted
if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      invoke("qweek_show_window").catch(() => {});
    });
  });
}
