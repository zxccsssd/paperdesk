import { useEffect, useReducer, useState } from "react";
import { Link, useParams } from "react-router-dom";

import { usePaperdeskClient } from "../../app/store";
import {
  TaskItemRecord,
  TaskProviderAttemptView,
} from "../../client/types";
import {
  initialTaskDetailState,
  taskDetailReducer,
} from "../../features/task-detail/reducer";

const failureStates = new Set([
  "partial_success",
  "failed",
  "retry_scheduled",
  "cancelled",
]);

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

function isFailureItem(item: TaskItemRecord): boolean {
  return failureStates.has(item.state);
}

function isRetryableFailure(item: TaskItemRecord): boolean {
  return isFailureItem(item) && item.retryable;
}

function isTerminalFailure(item: TaskItemRecord): boolean {
  return isFailureItem(item) && !item.retryable;
}

function isTerminalMetadataFailure(item: TaskItemRecord): boolean {
  return item.failure_stage === "metadata_resolution" && !item.retryable;
}

function describeFailureKind(item: TaskItemRecord): string {
  if (!isFailureItem(item)) {
    return "非失败态";
  }

  return item.retryable ? "可重试失败" : "终态失败";
}

function renderFailureKind(item: TaskItemRecord) {
  if (!isFailureItem(item)) {
    return <span className="muted">—</span>;
  }

  const className = item.retryable
    ? "status-pill status-failure-retryable"
    : "status-pill status-failure-terminal";

  return <span className={className}>{describeFailureKind(item)}</span>;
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
    <div className="attempt-summary">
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
              <span>{attempt.latency_ms} ms</span>
            </div>

            <div className="attempt-line attempt-line-muted">
              <time>{attempt.created_at}</time>
              {attempt.error_code ? <code>{attempt.error_code}</code> : <span>无错误码</span>}
            </div>
          </article>
        ))}
      </div>
    </div>
  );
}

export function TaskDetailPage() {
  const { taskId = "" } = useParams();
  const client = usePaperdeskClient();
  const [state, dispatch] = useReducer(taskDetailReducer, initialTaskDetailState);
  const [attemptsByItemId, setAttemptsByItemId] = useState<
    Record<string, TaskProviderAttemptView[]>
  >({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const loadDetail = async () => {
    setLoading(true);
    setError(null);
    setAttemptsByItemId({});

    try {
      const [detail, attemptsResponse] = await Promise.all([
        client.getTaskDetail(taskId),
        client.getTaskProviderAttempts(taskId),
      ]);

      dispatch({ type: "detail_loaded", payload: detail });
      setAttemptsByItemId(groupAttemptsByItem(attemptsResponse.attempts));
    } catch (loadError) {
      setError(loadError instanceof Error ? loadError.message : String(loadError));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadDetail();
  }, [taskId]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void | Promise<void>) | null = null;

    void client
      .subscribe((event) => {
        if (!disposed) {
          dispatch({ type: "event_received", payload: event });
        }
      })
      .then((dispose) => {
        unlisten = dispose;
      });

    return () => {
      disposed = true;
      if (unlisten) {
        void unlisten();
      }
    };
  }, [client]);

  const detail = state.detail;
  const items = detail?.items ?? [];
  const retryableFailureCount = items.filter(isRetryableFailure).length;
  const terminalFailureCount = items.filter(isTerminalFailure).length;
  const terminalMetadataFailureCount = items.filter(isTerminalMetadataFailure).length;

  return (
    <section className="page-panel">
      <header className="page-header">
        <div>
          <span className="eyebrow">UI-C</span>
          <h2>任务详情</h2>
          <p>页面状态仍以 `get_task_detail()` 为主快照，再并行补充 provider attempts 只读摘要。</p>
        </div>

        <div className="button-row">
          <button className="button-secondary" onClick={() => void loadDetail()}>
            刷新快照
          </button>
          <button
            className="button-primary"
            onClick={() => void client.startTask(taskId).then(loadDetail)}
          >
            启动
          </button>
          <button
            className="button-secondary"
            onClick={() => void client.stopTask(taskId).then(loadDetail)}
          >
            停止
          </button>
          <button className="button-secondary" onClick={() => void client.openTaskDir(taskId)}>
            打开目录
          </button>
        </div>
      </header>

      {loading ? <div className="empty-panel">正在加载任务详情…</div> : null}
      {error ? <div className="error-banner">{error}</div> : null}

      {detail ? (
        <>
          <div className="summary-grid">
            <article className="summary-card">
              <span>状态</span>
              <strong>{detail.task.status}</strong>
            </article>
            <article className="summary-card">
              <span>总数</span>
              <strong>{detail.task.summary_snapshot.total_items}</strong>
            </article>
            <article className="summary-card">
              <span>已完成</span>
              <strong>{detail.task.summary_snapshot.completed_items}</strong>
            </article>
            <article className="summary-card">
              <span>部分成功</span>
              <strong>{detail.task.summary_snapshot.partial_success_items}</strong>
            </article>
            <article className="summary-card">
              <span>失败</span>
              <strong>{detail.task.summary_snapshot.failed_items}</strong>
            </article>
            <article className="summary-card">
              <span>重复</span>
              <strong>{detail.task.summary_snapshot.duplicate_items}</strong>
            </article>
          </div>

          <div className="summary-grid">
            <article className="summary-card">
              <span>可重试失败</span>
              <strong>{retryableFailureCount}</strong>
            </article>
            <article className="summary-card">
              <span>终态失败</span>
              <strong>{terminalFailureCount}</strong>
            </article>
            <article className="summary-card">
              <span>Metadata 终态失败</span>
              <strong>{terminalMetadataFailureCount}</strong>
            </article>
          </div>

          <div className="inline-actions">
            <Link className="button-secondary" to={`/tasks/${taskId}/failures`}>
              查看失败明细
            </Link>
          </div>

          <section className="detail-section">
            <h3>任务信息</h3>
            <div className="meta-grid">
              <div>
                <span className="label">任务 ID</span>
                <code>{detail.task.task_id}</code>
              </div>
              <div>
                <span className="label">任务目录</span>
                <code>{detail.task.task_dir}</code>
              </div>
              <div>
                <span className="label">创建时间</span>
                <span>{detail.task.created_at}</span>
              </div>
              <div>
                <span className="label">更新时间</span>
                <span>{detail.task.updated_at}</span>
              </div>
            </div>
          </section>

          <section className="detail-section">
            <h3>条目诊断</h3>
            <div className="table-wrap">
              <table className="data-table">
                <thead>
                  <tr>
                    <th>#</th>
                    <th>DOI</th>
                    <th>状态</th>
                    <th>结果类型</th>
                    <th>failure_stage</th>
                    <th>failure_code</th>
                    <th>retry_count</th>
                    <th>retryable</th>
                    <th>provider_attempts</th>
                    <th>错误信息</th>
                  </tr>
                </thead>
                <tbody>
                  {detail.items.map((item) => {
                    const attempts = attemptsByItemId[item.item_id] ?? [];
                    const highlightTerminalMetadata = isTerminalMetadataFailure(item);

                    return (
                      <tr
                        className={highlightTerminalMetadata ? "diagnostic-row-terminal-metadata" : undefined}
                        key={item.item_id}
                      >
                        <td>{item.seq_no}</td>
                        <td className="mono">{item.normalized_doi}</td>
                        <td>
                          <span className={`status-pill status-${item.state}`}>{item.state}</span>
                        </td>
                        <td>
                          <div className="diagnostic-cell">
                            {renderFailureKind(item)}
                            {highlightTerminalMetadata ? (
                              <span className="diagnostic-note">metadata 终态失败</span>
                            ) : null}
                          </div>
                        </td>
                        <td>{item.failure_stage ?? "—"}</td>
                        <td>{item.failure_code ?? "—"}</td>
                        <td>{item.retry_count}</td>
                        <td>{item.retryable ? "true" : "false"}</td>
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

          <section className="detail-section">
            <h3>事件日志</h3>
            <div className="log-list">
              {state.logs.length === 0 ? (
                <p className="muted">当前还没有接收到增量日志事件。</p>
              ) : (
                state.logs.map((entry, index) => (
                  <article className="log-item" key={`${entry.occurred_at}-${index}`}>
                    <span className="status-pill status-log">{entry.level}</span>
                    <strong>{entry.stage}</strong>
                    <p>{entry.message}</p>
                    <time>{entry.occurred_at}</time>
                  </article>
                ))
              )}
            </div>
          </section>

          {state.recovery.length > 0 ? (
            <section className="detail-section">
              <h3>恢复记录</h3>
              <div className="log-list">
                {state.recovery.map((entry) => (
                  <article className="log-item" key={entry.occurred_at}>
                    <span className="status-pill status-warn">recovery</span>
                    <strong>{entry.recovered_states.join(", ")}</strong>
                    <p>{entry.message}</p>
                    <time>{entry.occurred_at}</time>
                  </article>
                ))}
              </div>
            </section>
          ) : null}
        </>
      ) : null}
    </section>
  );
}
