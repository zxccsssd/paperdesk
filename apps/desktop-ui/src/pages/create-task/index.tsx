import { FormEvent, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";

import { usePaperdeskClient } from "../../app/store";

function formatCreateTaskError(error: unknown): string {
  if (error instanceof Error && error.message.trim()) {
    return error.message;
  }

  if (error && typeof error === "object") {
    const structured = error as {
      message?: unknown;
      code?: unknown;
      stage?: unknown;
    };

    if (typeof structured.message === "string" && structured.message.trim()) {
      return structured.message;
    }

    const parts = [
      typeof structured.code === "string" && structured.code.trim()
        ? `code: ${structured.code}`
        : null,
      typeof structured.stage === "string" && structured.stage.trim()
        ? `stage: ${structured.stage}`
        : null,
    ].filter(Boolean);

    if (parts.length > 0) {
      return parts.join(" / ");
    }

    try {
      const serialized = JSON.stringify(error);
      if (serialized) {
        return serialized;
      }
    } catch {
      // Fall through to the generic string conversion below.
    }
  }

  return String(error);
}

export function CreateTaskPage() {
  const client = usePaperdeskClient();
  const navigate = useNavigate();
  const [displayName, setDisplayName] = useState("demo-doi-batch");
  const [inputSourceType, setInputSourceType] = useState("multiline_text");
  const [rawText, setRawText] = useState(
    "10.1038/s41586-023-06226-x\n10.1145/3613904.3642596",
  );
  const [importFileName, setImportFileName] = useState("batch.txt");
  const [metadataConcurrency, setMetadataConcurrency] = useState("4");
  const [downloadConcurrency, setDownloadConcurrency] = useState("2");
  const [metadataTimeout, setMetadataTimeout] = useState("15");
  const [downloadTimeout, setDownloadTimeout] = useState("90");
  const [retryLimit, setRetryLimit] = useState("2");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const previewLines = useMemo(
    () =>
      rawText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean),
    [rawText],
  );

  const onSubmit = async (event: FormEvent) => {
    event.preventDefault();
    setSaving(true);
    setError(null);

    try {
      const response = await client.createTask({
        display_name: displayName,
        input_source_type: inputSourceType,
        raw_input_lines: rawText.split(/\r?\n/),
        import_file_name: importFileName || null,
        runtime_config_override: {
          metadata_concurrency: Number(metadataConcurrency) || null,
          download_concurrency: Number(downloadConcurrency) || null,
          metadata_timeout_secs: Number(metadataTimeout) || null,
          download_timeout_secs: Number(downloadTimeout) || null,
          retry_limit: Number(retryLimit) || null,
        },
      });

      navigate(`/tasks/${response.task_id}`);
    } catch (submitError) {
      setError(formatCreateTaskError(submitError));
    } finally {
      setSaving(false);
    }
  };

  return (
    <section className="page-panel">
      <header className="page-header">
        <div>
          <span className="eyebrow">UI-B</span>
          <h2>新建任务</h2>
          <p>输入只组装成冻结的 `create_task.payload` 结构，然后交给 bridge command。</p>
        </div>
      </header>

      <form className="form-grid" onSubmit={onSubmit}>
        <label className="field">
          <span>任务名</span>
          <input value={displayName} onChange={(event) => setDisplayName(event.target.value)} />
        </label>

        <label className="field">
          <span>输入来源</span>
          <select
            value={inputSourceType}
            onChange={(event) => setInputSourceType(event.target.value)}
          >
            <option value="multiline_text">multiline_text</option>
            <option value="txt">txt</option>
            <option value="csv">csv</option>
          </select>
        </label>

        <label className="field field-full">
          <span>导入文件名</span>
          <input
            value={importFileName}
            onChange={(event) => setImportFileName(event.target.value)}
          />
        </label>

        <label className="field field-full">
          <span>DOI / CSV 内容</span>
          <textarea
            rows={12}
            value={rawText}
            onChange={(event) => setRawText(event.target.value)}
          />
        </label>

        <label className="field">
          <span>metadata concurrency</span>
          <input
            type="number"
            min={1}
            value={metadataConcurrency}
            onChange={(event) => setMetadataConcurrency(event.target.value)}
          />
        </label>

        <label className="field">
          <span>download concurrency</span>
          <input
            type="number"
            min={1}
            value={downloadConcurrency}
            onChange={(event) => setDownloadConcurrency(event.target.value)}
          />
        </label>

        <label className="field">
          <span>metadata timeout</span>
          <input
            type="number"
            min={1}
            value={metadataTimeout}
            onChange={(event) => setMetadataTimeout(event.target.value)}
          />
        </label>

        <label className="field">
          <span>download timeout</span>
          <input
            type="number"
            min={1}
            value={downloadTimeout}
            onChange={(event) => setDownloadTimeout(event.target.value)}
          />
        </label>

        <label className="field">
          <span>retry limit</span>
          <input
            type="number"
            min={1}
            value={retryLimit}
            onChange={(event) => setRetryLimit(event.target.value)}
          />
        </label>

        <div className="preview-panel field-full">
          <strong>输入预览</strong>
          <p>{previewLines.length} 条记录将被送入 `raw_input_lines`。</p>
          <div className="mono-list">
            {previewLines.map((line) => (
              <code key={line}>{line}</code>
            ))}
          </div>
        </div>

        {error ? <div className="error-banner field-full">{error}</div> : null}

        <div className="field-full form-actions">
          <button className="button-primary" disabled={saving} type="submit">
            {saving ? "创建中…" : "创建任务"}
          </button>
        </div>
      </form>
    </section>
  );
}
