import type { ReactNode } from "react";
import { useRef } from "react";

import { createClient } from "../client";
import type { PaperdeskClient } from "../client/types";
import { ClientContext } from "./store";

export function PaperdeskProvider({ children }: { children: ReactNode }) {
  const clientRef = useRef<PaperdeskClient | null>(null);
  if (!clientRef.current) {
    clientRef.current = createClient();
  }

  return (
    <ClientContext.Provider value={clientRef.current}>
      {children}
    </ClientContext.Provider>
  );
}
