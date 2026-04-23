import { createContext, useContext } from "react";

import type { PaperdeskClient } from "../client/types";

export const ClientContext = createContext<PaperdeskClient | null>(null);

export function usePaperdeskClient(): PaperdeskClient {
  const client = useContext(ClientContext);
  if (!client) {
    throw new Error("Paperdesk client is not available");
  }
  return client;
}
