import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { useQueryClient } from "@tanstack/react-query";
import { useSettingsQuery } from "@/lib/query/queries";
import SubscriptionQuotaFooter from "./SubscriptionQuotaFooter";
import CodexOauthQuotaFooter from "./CodexOauthQuotaFooter";
import { Search, ArrowUpRight, X, Check } from "lucide-react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useTranslation } from "react-i18next";
import { useProvidersQuery } from "@/lib/query/queries";
import { useSwitchProviderMutation } from "@/lib/query/mutations";
import { useUsageSummary, useUsageTrends } from "@/lib/query/usage";
import type { AppId } from "@/lib/api/types";

const APPS: Array<{ id: AppId; label: string }> = [
  { id: "claude", label: "Claude" },
  { id: "codex", label: "Codex" },
  { id: "gemini", label: "Gemini" },
  { id: "grokbuild", label: "Grok" },
  { id: "claude-desktop", label: "Desktop" },
];

export function TrayPanel() {
  const { t } = useTranslation();
  const client = useQueryClient();
  const { data: settings } = useSettingsQuery();
  const apps = APPS.filter((app) => settings?.visibleApps?.[app.id] !== false);
  const [selected, select] = useState<AppId>("claude");
  const [search, setSearch] = useState("");
  useEffect(() => {
    const refresh = () => {
      setSearch("");
      void client.invalidateQueries();
    };
    const dismiss = (e: KeyboardEvent) => {
      if (e.key === "Escape") void getCurrentWindow().hide();
    };
    window.addEventListener("focus", refresh);
    window.addEventListener("keydown", dismiss);
    return () => {
      window.removeEventListener("focus", refresh);
      window.removeEventListener("keydown", dismiss);
    };
  }, [client]);
  const appId = apps.find((app) => app.id === selected)?.id ?? apps[0]?.id;
  return (
    <main className="flex h-screen flex-col gap-3 overflow-hidden bg-background p-4 text-foreground">
      <header className="flex items-center justify-between">
        <button
          className="flex items-center gap-1 text-sm font-semibold hover:text-primary"
          onClick={() => void invoke("tray_panel_open_main")}
        >
          CC Switch <ArrowUpRight size={14} />
        </button>
        <button
          onClick={() => void getCurrentWindow().hide()}
          aria-label={t("common.close")}
          className="text-muted-foreground hover:text-foreground"
        >
          <X size={16} />
        </button>
      </header>
      <nav className="flex flex-wrap gap-1 rounded-lg bg-muted p-1">
        {apps.map((app) => (
          <button
            key={app.id}
            aria-pressed={app.id === appId}
            className="flex-1 rounded-md px-1 py-1.5 text-xs font-medium text-muted-foreground aria-pressed:bg-background aria-pressed:text-foreground aria-pressed:shadow-sm"
            onClick={() => {
              select(app.id);
              setSearch("");
            }}
          >
            {app.label}
          </button>
        ))}
      </nav>
      {appId && (
        <AppPanel
          key={appId}
          appId={appId}
          search={search}
          setSearch={setSearch}
        />
      )}
    </main>
  );
}

function AppPanel({
  appId,
  search,
  setSearch,
}: {
  appId: AppId;
  search: string;
  setSearch: (value: string) => void;
}) {
  const { t } = useTranslation();
  const { data } = useProvidersQuery(appId);
  const switchProvider = useSwitchProviderMutation(appId);
  const { data: usage } = useUsageSummary(
    { preset: "7d" },
    { appType: appId },
    { refetchInterval: false },
  );
  const providers = useMemo(
    () =>
      Object.values(data?.providers ?? {}).filter((provider) =>
        provider.name.toLowerCase().includes(search.trim().toLowerCase()),
      ),
    [data?.providers, search],
  );

  const current = data?.providers[data.currentProviderId];
  const { data: days = [] } = useUsageTrends(
    { preset: "7d" },
    { appType: appId },
    { refetchInterval: false },
  );
  const peak = Math.max(1, ...days.map((d) => d.requestCount));
  return (
    <>
      <section className="space-y-2 rounded-xl border border-border bg-card p-3">
        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="truncate font-medium">{current?.name ?? "—"}</span>
          <span className="shrink-0 text-muted-foreground">
            {t("tray.week")}
          </span>
        </div>
        <div className="flex items-end justify-between">
          <div className="text-lg font-semibold tabular-nums">
            {usage ? "$" + Number(usage.totalCost).toFixed(2) : "—"}
            <div className="text-xs font-normal text-muted-foreground">
              {usage?.totalRequests ?? "—"} {t("usage.totalRequests")} ·{" "}
              {usage?.realTotalTokens.toLocaleString() ?? "—"} tokens
            </div>
          </div>
          <div className="flex h-10 items-end gap-1">
            {days.map((d) => (
              <span
                key={d.date}
                title={d.date + " · " + d.requestCount}
                className="w-2 rounded-sm bg-primary/70"
                style={{
                  height: Math.max(4, (d.requestCount / peak) * 100) + "%",
                }}
              />
            ))}
          </div>
        </div>
        {current?.meta?.authBinding?.authProvider === "codex_oauth" ? (
          <CodexOauthQuotaFooter
            inline
            isCurrent
            meta={current.meta}
            autoQueryInterval={0}
          />
        ) : (
          current?.category === "official" &&
          appId !== "claude-desktop" && (
            <SubscriptionQuotaFooter
              inline
              isCurrent
              appId={appId}
              autoQueryInterval={0}
            />
          )
        )}
      </section>
      <label className="flex items-center gap-2 rounded-lg border border-border px-3 py-2 text-muted-foreground focus-within:border-primary">
        <Search size={14} />
        <input
          className="w-full bg-transparent text-sm text-foreground outline-none"
          placeholder={t("tray.search")}
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
      </label>
      <div className="min-h-0 flex-1 space-y-1 overflow-y-auto">
        {providers.map((provider) => (
          <button
            key={provider.id}
            aria-pressed={provider.id === current?.id}
            className="flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-sm hover:bg-muted aria-pressed:bg-primary/10 aria-pressed:text-primary"
            onClick={() =>
              switchProvider.mutate(provider.id, {
                onSuccess: () => {
                  void emit("provider-switched", {
                    appType: appId,
                    providerId: provider.id,
                  });
                },
              })
            }
            disabled={switchProvider.isPending || provider.id === current?.id}
          >
            <span className="truncate">{provider.name}</span>
            {provider.id === current?.id && <Check size={15} />}
          </button>
        ))}
        {providers.length === 0 && (
          <p className="p-4 text-center text-xs text-muted-foreground">
            {t("usage.noData")}
          </p>
        )}
      </div>
      {switchProvider.error && (
        <p
          role="alert"
          className="max-h-16 overflow-auto text-xs text-destructive"
        >
          {String(switchProvider.error)}
        </p>
      )}
    </>
  );
}
