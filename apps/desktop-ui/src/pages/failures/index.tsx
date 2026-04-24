import { useEffect, useMemo, useState } from "react";
import { Link, useParams } from "react-router-dom";

import { usePaperdeskClient } from "../../app/store";
import {
  TaskItemRecord,
  TaskProviderAttemptView,
} from "../../client/types";

const failureStates = [
  "partial_success",
  "failed",
  "retry_scheduled",
  "cancelled",
];

function groupAttemptsByItem(
  attempts: TaskProviderAttemptView[],
): Record<string, TaskProviderAttemptView[]> {
  const grouped: Record<string, TaskProviderAttemptView[]> = {};

  attempts.forEach((attempt) => {
    if (!grouped[attempt.item_id]) {
      grouped[attempt.item_id] = [];
    }
    grouped[attempt.item_id].push(attempt);
  });

  return grouped;
}

function countUniqueProviders(attempts: TaskProviderAttemptView[]): number {
  return new Set(attempts.map((attempt) => attempt.provider_name)).size;
}

function isRetryableFailure(item: TaskItemRecord): boolean {
  return item.retryable;
}

function isTerminalFailure(item: TaskItemRecord): boolean {
  return !item.retryable;
}

function isTerminalMetadataFailure(item: TaskItemRecord): boolean {
  return item.failure_stage === "metadata_resolution" && !item.retryable;
}

function FailureKindBadge({ item }: { item: TaskItemRecord }) {
  const label = item.retryable ? "可重试失败" : "终态失败";
  const className = item.retryable
    ? "status-pill status-failure-retryable"
    : "status-pill status-failure-terminal";

  return <span className={className}>{label}</span>;
}

function ProviderAttemptsSummary({
  attempts,
}: {
  attempts: TaskProviderAttemptView[];
}) {
  if (attempts.length === 0) {
    return <span className="muted">—</span>;
  }

  const providerCount = countUniqueProviders(attempts);

  return (
    <div className="attempt-summary attempt-summary-compact">
      <div className="attempt-summary-head">
        <strong>{attempts.length} 次尝试</strong>
        <span>{providerCount} 个 provider</span>
      </div>

      <div className="attempt-list">
        {attempts.map((attempt) => (
          <article
            className="attempt-list-item"
            key={`${attempt.item_id}-${attempt.provider_name}-${attempt.created_at}-${attempt.stage}`}
          >
            <div className="attempt-line">
              <strong>{attempt.provider_name}</strong>
              <span>{attempt.stage}</span>
              <span>{attempt.result_status}</span>
            </div>

            <div className="attempt-line attempt-line-muted">
              <span>{attempt.latency_ms} ms</span>
              {attempt.error_code ? <code>{attempt.error_code}</code> : <span>无错误码</span>}
            </div>
          </article>
        ))}
      </div>
    </div>
  );
}

export function FailuresPage() {
  const { taskId = "" } = useParams();
  const client = usePaperdeskClient();
  const [items, setItems] = useState<TaskItemRecord[]>([]);
  const [attemptsByItemId, setAttemptsByItemId] = useState<
    Record<string, TaskProviderAttemptView[]>
  >({});
  const [selected, setSelected] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);

  const load = async () => {
    setError(null);
    setAttemptsByItemId({});
    setSelected([]);

    try {
      const [response, attemptsResponse] = await Promise.all([
        client.getTaskItems(taskId, {
          statuses: failureStates,
          search: null,
        }),
        client.getTaskProviderAttempts(taskId),
      ]);

      setItems(response.items);
      setAttemptsByItemId(groupAttemptsByItem(attemptsResponse.attempts));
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

  const retryableFailureCount = items.filter(isRetryableFailure).length;
  const terminalFailureCount = items.filter(isTerminalFailure).length;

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
          <p>列表仍基于 `get_task_items(filter)`，同时并行补充 provider attempts 摘要。</p>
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

      <div className="summary-grid">
        <article className="summary-card">
          <span>可重试失败</span>
          <strong>{retryableFailureCount}</strong>
        </article>
        <article className="summary-card">
          <span>终态失败</span>
          <strong>{terminalFailureCount}</strong>
        </article>
      </div>

      <div className="table-wrap">
        <table className="data-table">
          <thead>
            <tr>
              <th>
                <input checked={allSelected} onChange={toggleAll} type="checkbox" />
              </th>
              <th>DOI</th>
              <th>状态</th>
              <th>结果类型</th>
              <th>failure_stage</th>
              <th>failure_code</th>
              <th>retry_count</th>
              <th>provider_attempts</th>
              <th>错误信息</th>
            </tr>
          </thead>
          <tbody>
            {items.map((item) => {
              const attempts = attemptsByItemId[item.item_id] ?? [];
              const highlightTerminalMetadata = isTerminalMetadataFailure(item);

              return (
                <tr
                  className={highlightTerminalMetadata ? "diagnostic-row-terminal-metadata" : undefined}
                  key={item.item_id}
                >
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
                    <span className={`status-pill status-${item.state}`}>{item.state}</span>
                  </td>
                  <td>
                    <div className="diagnostic-cell">
                      <FailureKindBadge item={item} />
                      {highlightTerminalMetadata ? (
                        <span className="diagnostic-note">metadata 终态失败</span>
                      ) : null}
                    </div>
                  </td>
                  <td>{item.failure_stage ?? "—"}</td>
                  <td>{item.failure_code ?? "—"}</td>
                  <td>{item.retry_count}</td>
                  <td>
                    <ProviderAttemptsSummary attempts={attempts} />
                  </td>
                  <td>{item.failure_message ?? "—"}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </section>
  );
}
