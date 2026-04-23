import { HashRouter, Route, Routes } from "react-router-dom";

import { AppLayout } from "./layout";
import { CreateTaskPage } from "../pages/create-task";
import { FailuresPage } from "../pages/failures";
import { SettingsPage } from "../pages/settings";
import { TaskDetailPage } from "../pages/task-detail";
import { TasksPage } from "../pages/tasks";

export function AppRoutes() {
  return (
    <HashRouter>
      <Routes>
        <Route element={<AppLayout />}>
          <Route path="/" element={<TasksPage />} />
          <Route path="/create" element={<CreateTaskPage />} />
          <Route path="/tasks/:taskId" element={<TaskDetailPage />} />
          <Route path="/tasks/:taskId/failures" element={<FailuresPage />} />
          <Route path="/settings" element={<SettingsPage />} />
        </Route>
      </Routes>
    </HashRouter>
  );
}
