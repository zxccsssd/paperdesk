import { useEffect, useMemo, useState } from "react";

import { usePaperdeskClient } from "../../app/store";
import {
  AppSettings,
  SettingsPayload,
  TestLlmProviderResponse,
} from "../../client/types";

function toSettingsPayload(settings: AppSettings): SettingsPayload {
  return {
    workspace_root: settings.workspace_root,
    tasks_root: settings.tasks_root,
    db_path: settings.db_path,
    metadata_concurrency_default: settings.metadata_concurrency_default,
    download_concurrency_default: settings.download_concurrency_default,
    metadata_timeout_secs: settings.metadata_timeout_secs,
    download_timeout_secs: settings.download_timeout_secs,
    retry_limit_default: settings.retry_limit_default,
    provider_profiles: settings.provider_profiles.map((profile) => ({
      provider_name: profile.provider_name,
      enabled: profile.enabled,
      contact_email: profile.contact_email,
      api_key: profile.api_key,
      base_url: profile.base_url,
      max_concurrency: profile.max_concurrency,
      min_request_interval_ms: profile.min_request_interval_ms,
      max_attempts: profile.retry_policy.max_attempts,
      base_delay_ms: profile.backoff_policy.base_delay_ms,
      max_delay_ms: profile.backoff_policy.max_delay_ms,
      daily_budget: profile.daily_budget,
      user_agent_suffix: profile.user_agent_suffix,
    })),
    llm_provider_config: {
      ...settings.llm_provider_config,
    },
  };
}

export function SettingsPage() {
  const client = usePaperdeskClient();
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [saving, setSaving] = useState(false);
  const [health, setHealth] = useState<TestLlmProviderResponse | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void client
      .getSettings()
      .then((response) => setSettings(response.settings))
      .catch((loadError) =>
        setError(loadError instanceof Error ? loadError.message : String(loadError)),
      );
  }, []);

  const payload = useMemo(
    () => (settings ? toSettingsPayload(settings) : null),
    [settings],
  );

  if (!settings || !payload) {
    return (
      <section className="page-panel">
        <header className="page-header">
          <div>
            <span className="eyebrow">B039</span>
            <h2>设置与模型连通性</h2>
          </div>
        </header>
        {error ? <div className="error-banner">{error}</div> : <div className="empty-panel">正在加载设置…</div>}
      </section>
    );
  }

  return (
    <section className="page-panel">
      <header className="page-header">
        <div>
          <span className="eyebrow">B039</span>
          <h2>设置与模型连通性</h2>
          <p>设置页只对接 `get_settings / save_settings / test_llm_provider` 三个 commands。</p>
        </div>
        <div className="button-row">
          <button
            className="button-secondary"
            onClick={() =>
              void client
                .testLlmProvider({
                  base_url: settings.llm_provider_config.base_url,
                  api_key: settings.llm_provider_config.api_key,
                  model_name: settings.llm_provider_config.model_name,
                  timeout_secs: settings.llm_provider_config.timeout_secs,
                })
                .then(setHealth)
            }
          >
            测试连通性
          </button>
          <button
            className="button-primary"
            disabled={saving}
            onClick={() => {
              setSaving(true);
              void client
                .saveSettings(payload)
                .then((response) => {
                  setSettings(response.settings);
                  setError(null);
                })
                .catch((saveError) =>
                  setError(
                    saveError instanceof Error ? saveError.message : String(saveError),
                  ),
                )
                .finally(() => setSaving(false));
            }}
          >
            {saving ? "保存中…" : "保存设置"}
          </button>
        </div>
      </header>

      {error ? <div className="error-banner">{error}</div> : null}

      <div className="form-grid">
        <label className="field">
          <span>workspace_root</span>
          <input
            value={settings.workspace_root}
            onChange={(event) =>
              setSettings((current) =>
                current ? { ...current, workspace_root: event.target.value } : current,
              )
            }
          />
        </label>
        <label className="field">
          <span>tasks_root</span>
          <input
            value={settings.tasks_root}
            onChange={(event) =>
              setSettings((current) =>
                current ? { ...current, tasks_root: event.target.value } : current,
              )
            }
          />
        </label>
        <label className="field field-full">
          <span>db_path</span>
          <input
            value={settings.db_path}
            onChange={(event) =>
              setSettings((current) =>
                current ? { ...current, db_path: event.target.value } : current,
              )
            }
          />
        </label>

        <label className="field">
          <span>metadata concurrency</span>
          <input
            type="number"
            min={1}
            value={settings.metadata_concurrency_default}
            onChange={(event) =>
              setSettings((current) =>
                current
                  ? {
                      ...current,
                      metadata_concurrency_default: Number(event.target.value),
                    }
                  : current,
              )
            }
          />
        </label>
        <label className="field">
          <span>download concurrency</span>
          <input
            type="number"
            min={1}
            value={settings.download_concurrency_default}
            onChange={(event) =>
              setSettings((current) =>
                current
                  ? {
                      ...current,
                      download_concurrency_default: Number(event.target.value),
                    }
                  : current,
              )
            }
          />
        </label>
        <label className="field">
          <span>metadata timeout</span>
          <input
            type="number"
            min={1}
            value={settings.metadata_timeout_secs}
            onChange={(event) =>
              setSettings((current) =>
                current
                  ? {
                      ...current,
                      metadata_timeout_secs: Number(event.target.value),
                    }
                  : current,
              )
            }
          />
        </label>
        <label className="field">
          <span>download timeout</span>
          <input
            type="number"
            min={1}
            value={settings.download_timeout_secs}
            onChange={(event) =>
              setSettings((current) =>
                current
                  ? {
                      ...current,
                      download_timeout_secs: Number(event.target.value),
                    }
                  : current,
              )
            }
          />
        </label>

        <section className="detail-section field-full">
          <h3>Provider 配置</h3>
          <div className="provider-list">
            {settings.provider_profiles.map((profile, index) => (
              <article className="provider-card" key={profile.provider_name}>
                <div className="provider-card-top">
                  <strong>{profile.provider_name}</strong>
                  <label className="toggle">
                    <input
                      checked={profile.enabled}
                      onChange={(event) =>
                        setSettings((current) => {
                          if (!current) {
                            return current;
                          }
                          const next = [...current.provider_profiles];
                          next[index] = {
                            ...next[index],
                            enabled: event.target.checked,
                          };
                          return { ...current, provider_profiles: next };
                        })
                      }
                      type="checkbox"
                    />
                    启用
                  </label>
                </div>
                <div className="provider-grid">
                  <label className="field">
                    <span>base_url</span>
                    <input
                      value={profile.base_url}
                      onChange={(event) =>
                        setSettings((current) => {
                          if (!current) {
                            return current;
                          }
                          const next = [...current.provider_profiles];
                          next[index] = {
                            ...next[index],
                            base_url: event.target.value,
                          };
                          return { ...current, provider_profiles: next };
                        })
                      }
                    />
                  </label>
                  <label className="field">
                    <span>contact_email</span>
                    <input
                      value={profile.contact_email ?? ""}
                      onChange={(event) =>
                        setSettings((current) => {
                          if (!current) {
                            return current;
                          }
                          const next = [...current.provider_profiles];
                          next[index] = {
                            ...next[index],
                            contact_email: event.target.value || null,
                          };
                          return { ...current, provider_profiles: next };
                        })
                      }
                    />
                  </label>
                </div>
              </article>
            ))}
          </div>
        </section>

        <section className="detail-section field-full">
          <h3>LLM 配置</h3>
          <div className="provider-grid">
            <label className="field">
              <span>base_url</span>
              <input
                value={settings.llm_provider_config.base_url}
                onChange={(event) =>
                  setSettings((current) =>
                    current
                      ? {
                          ...current,
                          llm_provider_config: {
                            ...current.llm_provider_config,
                            base_url: event.target.value,
                          },
                        }
                      : current,
                  )
                }
              />
            </label>
            <label className="field">
              <span>model_name</span>
              <input
                value={settings.llm_provider_config.model_name}
                onChange={(event) =>
                  setSettings((current) =>
                    current
                      ? {
                          ...current,
                          llm_provider_config: {
                            ...current.llm_provider_config,
                            model_name: event.target.value,
                          },
                        }
                      : current,
                  )
                }
              />
            </label>
            <label className="field">
              <span>timeout_secs</span>
              <input
                type="number"
                min={1}
                value={settings.llm_provider_config.timeout_secs}
                onChange={(event) =>
                  setSettings((current) =>
                    current
                      ? {
                          ...current,
                          llm_provider_config: {
                            ...current.llm_provider_config,
                            timeout_secs: Number(event.target.value),
                          },
                        }
                      : current,
                  )
                }
              />
            </label>
          </div>
        </section>

        {health ? (
          <div className={health.result.ok ? "success-banner field-full" : "error-banner field-full"}>
            <strong>{health.result.provider_name}</strong>
            <p>{health.result.message}</p>
            <time>{health.result.checked_at}</time>
          </div>
        ) : null}
      </div>
    </section>
  );
}
