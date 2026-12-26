import { invoke } from "@tauri-apps/api/core";
import type { QweekData } from "./types";

function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Loads Qweek data from native Rust disk storage (%APPDATA%\Qweek\qweek-data.json).
 */
export async function pullWorkspaceFromCloud(): Promise<QweekData | null> {
  if (!isTauri()) return null;
  try {
    const payload = await invoke<QweekData | null>("qweek_load_data");
    if (!payload || !payload.tasks || !payload.lists || !payload.settings) {
      return null;
    }
    return payload;
  } catch {
    return null;
  }
}

/**
 * Atomically persists Qweek data to native Rust disk storage with automatic .bak backup.
 */
export async function pushWorkspaceToCloud(
  workspace: QweekData
): Promise<{ ok: boolean; error?: string }> {
  if (!isTauri()) return { ok: false, error: "Not running in Tauri" };
  try {
    await invoke("qweek_save_data", { data: workspace });
    return { ok: true };
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
}

export async function exportFileNative(
  defaultName: string,
  contents: string,
  extension: "json" | "ics"
): Promise<string | null> {
  if (!isTauri()) return null;
  return invoke<string | null>("qweek_export_file", {
    defaultName,
    contents,
    extension,
  });
}

export async function importFileNative(
  extension: "json" | "ics"
): Promise<string | null> {
  if (!isTauri()) return null;
  return invoke<string | null>("qweek_import_file", { extension });
}

export async function revealDataFolder(): Promise<void> {
  if (!isTauri()) return;
  await invoke("qweek_reveal_data_folder");
}
