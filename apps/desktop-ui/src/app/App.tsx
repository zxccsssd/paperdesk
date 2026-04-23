import { AppRoutes } from "./routes";
import { PaperdeskProvider } from "./store_provider";

export function App() {
  return (
    <PaperdeskProvider>
      <AppRoutes />
    </PaperdeskProvider>
  );
}
