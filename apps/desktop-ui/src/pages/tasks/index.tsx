import { useEffect, useState } from "react";
import { Link } from "react-router-dom";

import { TaskListItem } from "../../client/types";
import { usePaperdeskClient } from "../../app/store";

export function TasksPage() {
  const client = usePaperdeskClient();
  const [tasks, setTasks] = useState<TaskListItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadTasks = async () => {
    setLoading(true);
    setError(null);
    try {
      setTasks(await client.listTasks());
    } catch (loadError) {
      setError(loadError instanceof Error ? loadError.message : String(loadError));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadTasks();
  }, []);

  return (
    <section className="page-panel">
      <header className="page-header">
        <div>
          <span className="eyebrow">UI-B</span>
          <h2>任务列表</h2>
          <p>只依赖 `list_tasks()` 的稳定 payload 渲染状态，不反推 core 内部。</p>
        </div>
        <button className="button-secondary" onClick={() => void loadTasks()}>
          刷新
        </button>
      </header>

      {loading ? <div className="empty-panel">正在加载任务列表…</div> : null}
      {error ? <div className="error-banner">{error}</div> : null}

      {!loading && tasks.length === 0 ? (
        <div className="empty-panel">
          <p>还没有任务。</p>
          <Link className="button-primary" to="/create">
            去创建第一个任务
          </Link>
        </div>
      ) : null}

      <div className="card-grid">
        {tasks.map((task) => (
          <article className="task-card" key={task.task_id}>
            <div className="task-card-top">
              <span className={`status-pill status-${task.status}`}>
                {task.status}
              </span>
              <span className="timestamp">{task.updated_at}</span>
            </div>
            <h3>{task.display_name}</h3>
            <p className="mono">{task.task_id}</p>
            <Link className="button-primary" to={`/tasks/${task.task_id}`}>
              查看详情
            </Link>
          </article>
        ))}
      </div>
    </section>
  );
}
