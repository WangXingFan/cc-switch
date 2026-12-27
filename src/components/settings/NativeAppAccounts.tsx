import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { settingsApi } from "@/lib/api";
import type { Settings } from "@/types";

interface DshStatus {
  signedIn: boolean;
  expired: boolean;
  profile?: { name?: string; contact?: string };
  wallets: { currency: string; balance: string }[];
  error?: string;
}
interface WbStatus {
  status: {
    accounts: {
      id: string;
      nickname?: string;
      plan?: string;
      expired: boolean;
    }[];
    current_account_id?: string;
  };
  live: {
    edition?: "cn" | "global";
    running: boolean;
    signedIn: boolean;
    imported: boolean;
    uncollectedLogin?: string;
  };
}

export function NativeAppAccounts({ app }: { app: "dsh" | "workbuddy" }) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const [busy, setBusy] = useState(false);
  const [flow, setFlow] = useState<string>();
  const flowRef = useRef<string>();
  const [quota, setQuota] = useState<Record<string, string>>({});
  const [pendingRemove, setPendingRemove] = useState<string>();
  const settings = useQuery({
    queryKey: ["settings"],
    queryFn: () => settingsApi.get(),
  });
  const dsh = useQuery({
    queryKey: ["nativeDshAccount"],
    queryFn: () =>
      invoke<DshStatus>("dsh_account_status", {
        remote: !settings.data?.officialQuotaManualOnly,
      }),
    enabled: app === "dsh" && !!settings.data,
  });
  const desktop = useQuery({
    queryKey: ["nativeDshDesktop"],
    queryFn: () =>
      invoke<{ installed: boolean; installPath?: string; version?: string }>(
        "get_dsh_desktop_status",
      ),
    enabled: app === "dsh",
  });
  const wb = useQuery({
    queryKey: ["nativeWorkbuddyAccounts"],
    queryFn: () => invoke<WbStatus>("workbuddy_accounts"),
    enabled: app === "workbuddy",
    refetchInterval: app === "workbuddy" ? 10000 : false,
  });
  useEffect(() => {
    flowRef.current = flow;
  }, [flow]);
  useEffect(
    () => () => {
      if (flowRef.current)
        void invoke("dsh_account_login_cancel", { flowId: flowRef.current });
    },
    [],
  );
  useEffect(() => {
    if (!flow) return;
    let active = true;
    const id = window.setInterval(async () => {
      try {
        if (
          (await invoke<boolean>("dsh_account_login_poll", { flowId: flow })) &&
          active
        ) {
          setFlow(undefined);
          await dsh.refetch();
        }
      } catch (error) {
        if (active) {
          setFlow(undefined);
          toast.error(String(error));
        }
      }
    }, 1500);
    return () => {
      active = false;
      window.clearInterval(id);
    };
  }, [flow]);
  const action = async (job: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await job();
      await client.invalidateQueries({
        queryKey:
          app === "dsh" ? ["nativeDshAccount"] : ["nativeWorkbuddyAccounts"],
      });
    } catch (error) {
      toast.error(String(error));
    } finally {
      setBusy(false);
    }
  };
  const wbAction = (actionName: string, accountId?: string) =>
    action(() =>
      invoke("workbuddy_account_action", { action: actionName, accountId }),
    );
  const directory =
    app === "dsh"
      ? "dshConfigDir"
      : (settings.data?.workbuddyEdition ?? wb.data?.live.edition) === "global"
        ? "workbuddyAiConfigDir"
        : "workbuddyConfigDir";
  const saveSettings = async (updates: Partial<Settings>) => {
    if (!settings.data) return;
    await action(async () => {
      await settingsApi.save({ ...settings.data, ...updates });
      await client.invalidateQueries({ queryKey: ["settings"] });
      await client.invalidateQueries({ queryKey: ["providers", app] });
    });
  };
  return (
    <section className="space-y-4 rounded-xl border border-border/60 bg-card/60 p-6">
      <h4 className="font-medium">
        {app === "dsh" ? "DeepSeek Harness" : "WorkBuddy"}
      </h4>
      {app === "workbuddy" && (
        <div className="space-y-2">
          <Label htmlFor="workbuddy-edition">
            {t("nativeApps.edition", "版本")}
          </Label>
          <select
            id="workbuddy-edition"
            className="h-9 w-full rounded-md border bg-background px-3"
            value={
              settings.data?.workbuddyEdition ?? wb.data?.live.edition ?? "cn"
            }
            disabled={busy}
            onChange={(e) =>
              void saveSettings({
                workbuddyEdition: e.target.value as "cn" | "global",
              })
            }
          >
            <option value="cn">WorkBuddy（国内版）</option>
            <option value="global">WorkBuddy AI（国际版）</option>
          </select>
        </div>
      )}
      <div className="space-y-2">
        <Label htmlFor={`native-dir-${app}`}>
          {t("nativeApps.configDir", "自定义配置目录（留空使用默认目录）")}
        </Label>
        <Input
          id={`native-dir-${app}`}
          key={directory + String(settings.data?.[directory] ?? "")}
          defaultValue={settings.data?.[directory] ?? ""}
          onBlur={(e) => {
            if (e.target.value !== (settings.data?.[directory] ?? ""))
              void saveSettings({
                [directory]: e.target.value.trim() || undefined,
              });
          }}
        />
      </div>
      {app === "dsh" ? (
        <>
          <p className="break-all text-sm text-muted-foreground">
            {t("nativeApps.desktop", "桌面版")}:{" "}
            {desktop.data?.installed
              ? `${desktop.data.version ?? ""} ${desktop.data.installPath ?? ""}`
              : t(
                  "nativeApps.desktopMissing",
                  "未检测到，可与命令行版共用账号和配置",
                )}
          </p>
          {dsh.isLoading ? (
            <p>{t("common.loading", "加载中…")}</p>
          ) : (
            <p className="text-sm">
              {dsh.data?.signedIn
                ? `${dsh.data.profile?.name ?? dsh.data.profile?.contact ?? t("nativeApps.signedIn", "已登录")}${dsh.data.expired ? ` · ${t("nativeApps.expired", "登录已过期")}` : ""}`
                : t("nativeApps.signedOut", "尚未登录官方账号")}
            </p>
          )}
          {!!dsh.data?.wallets.length && (
            <p className="text-sm">
              {dsh.data.wallets
                .map((w) => `${w.balance} ${w.currency}`)
                .join(" · ")}
            </p>
          )}
          {(dsh.error || dsh.data?.error) && (
            <p role="alert" className="text-sm text-destructive">
              {String(dsh.error ?? dsh.data?.error)}
            </p>
          )}
          <div className="flex flex-wrap gap-2">
            <Button
              size="sm"
              disabled={busy || !!flow}
              onClick={() =>
                void action(async () => {
                  const login = await invoke<{
                    flowId: string;
                    authUrl: string;
                  }>("dsh_account_login_start");
                  setFlow(login.flowId);
                  try {
                    await settingsApi.openExternal(login.authUrl);
                  } catch (error) {
                    await invoke("dsh_account_login_cancel", {
                      flowId: login.flowId,
                    });
                    setFlow(undefined);
                    throw error;
                  }
                })
              }
            >
              {t("nativeApps.login", "登录官方账号")}
            </Button>
            {flow && (
              <Button
                size="sm"
                variant="outline"
                onClick={() =>
                  void action(async () => {
                    await invoke("dsh_account_login_cancel", { flowId: flow });
                    setFlow(undefined);
                  })
                }
              >
                {t("common.cancel", "取消")}
              </Button>
            )}
            <Button
              size="sm"
              variant="outline"
              disabled={busy}
              onClick={() =>
                void action(async () => {
                  const status = await invoke<DshStatus>("dsh_account_status", {
                    remote: true,
                  });
                  client.setQueryData(["nativeDshAccount"], status);
                })
              }
            >
              {t("nativeApps.refresh", "刷新额度")}
            </Button>
            {dsh.data?.signedIn && (
              <Button
                size="sm"
                variant="outline"
                disabled={busy}
                onClick={() =>
                  void action(() => invoke("dsh_account_sign_out"))
                }
              >
                {t("nativeApps.signOut", "退出登录")}
              </Button>
            )}
          </div>
        </>
      ) : (
        <>
          <p className="text-sm text-muted-foreground">
            {t(
              "nativeApps.wbHint",
              "在 WorkBuddy 中登录后收录账号。切换账号前，请先退出对应版本的 WorkBuddy。",
            )}
          </p>
          {wb.error && (
            <p role="alert" className="text-sm text-destructive">
              {String(wb.error)}
            </p>
          )}
          {wb.data?.live.uncollectedLogin && (
            <p className="text-sm">{wb.data.live.uncollectedLogin}</p>
          )}
          <div className="flex flex-wrap gap-2">
            <Button
              size="sm"
              disabled={busy}
              onClick={() => void wbAction("import")}
            >
              {t("nativeApps.importLogin", "收录当前登录")}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={busy}
              onClick={() =>
                void action(() => invoke("workbuddy_account_open_app"))
              }
            >
              {t("nativeApps.openApp", "打开 WorkBuddy")}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={busy || wb.data?.live.running}
              onClick={() => void wbAction("new")}
            >
              {t("nativeApps.newLogin", "准备登录其他账号")}
            </Button>
          </div>
          {wb.data?.status.accounts.map((account) => (
            <div key={account.id} className="space-y-2 rounded-lg border p-3">
              <div className="text-sm">
                {account.nickname || account.id}{" "}
                {account.plan && `· ${account.plan}`}{" "}
                {account.id === wb.data?.status.current_account_id &&
                  `· ${t("nativeApps.current", "当前账号")}`}{" "}
                {account.expired && `· ${t("nativeApps.expired", "已过期")}`}
              </div>
              {quota[account.id] && (
                <p className="whitespace-pre-wrap break-all text-xs text-muted-foreground">
                  {quota[account.id]}
                </p>
              )}
              <div className="flex flex-wrap gap-2">
                <Button
                  size="sm"
                  variant="outline"
                  disabled={busy || wb.data?.live.running || account.expired}
                  onClick={() => void wbAction("switch", account.id)}
                >
                  {t("nativeApps.switch", "切换")}
                </Button>
                <Button
                  size="sm"
                  variant="outline"
                  disabled={busy}
                  onClick={() =>
                    void action(async () => {
                      const result = await invoke<any>(
                        "workbuddy_account_quota",
                        { accountId: account.id, force: true },
                      );
                      const snapshot = result.snapshot;
                      setQuota((old) => ({
                        ...old,
                        [account.id]: snapshot
                          ? `${snapshot.planName ?? snapshot.plan ?? ""} ${t("nativeApps.credits", "剩余积分")}: ${snapshot.remaining ?? snapshot.balance ?? snapshot.totalRemaining ?? "—"}${result.error ? ` · ${result.error}` : ""}`
                          : (result.error ??
                            t(
                              "nativeApps.quotaUnavailable",
                              "请在对应账号登录的 WorkBuddy 中刷新额度",
                            )),
                      }));
                    })
                  }
                >
                  {t("nativeApps.refresh", "刷新额度")}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy}
                  onClick={() => setPendingRemove(account.id)}
                >
                  {t("common.delete", "删除")}
                </Button>
                {pendingRemove === account.id && (
                  <>
                    <Button
                      size="sm"
                      variant="destructive"
                      onClick={() => {
                        setPendingRemove(undefined);
                        void wbAction("remove", account.id);
                      }}
                    >
                      {t("common.confirm", "确认")}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => setPendingRemove(undefined)}
                    >
                      {t("common.cancel", "取消")}
                    </Button>
                  </>
                )}
              </div>
            </div>
          ))}
        </>
      )}
    </section>
  );
}
