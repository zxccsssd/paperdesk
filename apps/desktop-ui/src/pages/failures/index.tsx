import { useEffect, useMemo, useState } from "react";
import { Link, useParams } from "react-router-dom";

import { usePaperdeskClient } from "../../app/store";
import { TaskItemRecord } from "../../client/types";

const failureStates = [
  "partial_success",
  "failed",
  "retry_scheduled",
  "cancelled",
];

export function FailuresPage() {
  const { taskId = "" } = useParams();
  const client = usePaperdeskClient();
  const [items, setItems] = useState<TaskItemRecord[]>([]);
  const [selected, setSelected] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  const load = async () => {
    setError(null);
    try {
      const response = await client.getTaskItems(taskId, {
        statuses: failureStates,
        search: null,
      });
      setItems(response.items);
    } catch (loadError) {
      setError(loadError instanceof Error ? loadError.message : String(loadError));
    }
  };

  useEffect(() => {
    void load();
  }, [taskId]);

  const allSelected = useMemo(
    () => items.length > 0 && selected.length === items.length,
    [items, selected],
  );

  const toggleAll = () => {
    setSelected(allSelected ? [] : items.map((item) => item.item_id));
  };

  const retrySelected = async () => {
    if (selected.length === 0) {
      return;
    }
    await client.retryItems({
      task_id: taskId,
      item_ids: selected,
    });
    setSelected([]);
    await load();
  };

  return (
    <section className="page-panel">
      <header className="page-header">
        <div>
          <span className="eyebrow">B038</span>
          <h2>失败明细</h2>
          <p>当前页面只依赖 `get_task_items(filter)` 的稳定字段，不读取 CSV 镜像。</p>
        </div>
        <div className="button-row">
          <Link className="button-secondary" to={`/tasks/${taskId}`}>
            返回详情
          </Link>
          <button className="button-primary" onClick={() => void retrySelected()}>
            重试选中项
          </button>
        </div>
      </header>

      {error ? <div className="error-banner">{error}</div> : null}

      <div className="table-wrap">
        <table className="data-table">
          <thead>
            <tr>
              <th>
                <input
                  checked={allSelected}
                  onChange={toggleAll}
                  type="checkbox"
                />
              </th>
              <th>DOI</th>
              <th>状态</th>
              <th>阶段</th>
              <th>错误码</th>
              <th>错误信息</th>
            </tr>
          </thead>
          <tbody>
            {items.map((item) => (
              <tr key={item.item_id}>
                <td>
                  <input
                    checked={selected.includes(item.item_id)}
                    onChange={() =>
                      setSelected((current) =>
                        current.includes(item.item_id)
                          ? current.filter((id) => id !== item.item_id)
                          : [...current, item.item_id],
                      )
                    }
                    type="checkbox"
                  />
                </td>
                <td className="mono">{item.normalized_doi}</td>
                <td>
                  <span className={`status-pill status-${item.state}`}>
                    {item.state}
                  </span>
                </td>
                <td>{item.failure_stage ?? "—"}</td>
                <td>{item.failure_code ?? "—"}</td>
                <td>{item.failure_message ?? "—"}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}
