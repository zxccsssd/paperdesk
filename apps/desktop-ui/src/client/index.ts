import { createMockClient } from "./mock";
import { createTauriClient } from "./tauri";
import { PaperdeskClient } from "./types";

export * from "./types";

export function createClient(): PaperdeskClient {
  const forced = import.meta.env.VITE_PAPERDESK_CLIENT;
  if (forced === "mock") {
    return createMockClient();
  }

  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    return createTauriClient();
  }

  return createMockClient();
}
