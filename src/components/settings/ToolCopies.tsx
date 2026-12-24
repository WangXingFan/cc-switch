import { useState } from "react";
import { useTranslation } from "react-i18next";
import { settingsApi, type ToolInstallationReport } from "@/lib/api/settings";
import { Button } from "@/components/ui/button";
import { toast } from "sonner";

type Action = Parameters<typeof settingsApi.manageToolCopy>[1];
export function ToolCopies({
  tool,
  disabled,
  refresh,
}: {
  tool: string;
  disabled: boolean;
  refresh: () => Promise<void>;
}) {
  const { t } = useTranslation();
  const [report, setReport] = useState<ToolInstallationReport>();
  const [pending, setPending] = useState<{ action: Action; path?: string }>();
  const [busy, setBusy] = useState(false);
  const run = async (action?: Action, path?: string) => {
    setBusy(true);
    setPending(undefined);
    try {
      if (action) await settingsApi.manageToolCopy(tool, action, path);
      const [result] = await settingsApi.probeToolInstallations([tool]);
      setReport(result);
      if (action) await refresh();
    } catch (error) {
      toast.error(String(error));
    } finally {
      setBusy(false);
    }
  };
  const button = (action: Action, path?: string) => (
    <Button
      type="button"
      size="sm"
      className="h-6 px-2 text-xs"
      variant="outline"
      disabled={busy || disabled}
      onClick={() =>
        action === "select" || action === "reset"
          ? void run(action, path)
          : setPending({ action, path })
      }
    >
      {t("toolCopies." + action)}
    </Button>
  );
  return (
    <details
      className="min-w-0 text-xs"
      onToggle={(e) => {
        if (e.currentTarget.open) void run();
        else setPending(undefined);
      }}
    >
      <summary className="cursor-pointer text-primary">
        {t("toolCopies.title")}
      </summary>
      <p className="my-2 text-muted-foreground">{t("toolCopies.hint")}</p>
      {busy && <p aria-live="polite">{t("common.loading")}</p>}
      {report?.installs.map((copy) => (
        <div key={copy.path} className="space-y-1 border-t py-2">
          <div className="flex flex-wrap items-center gap-2 font-medium">
            {copy.version ?? t("settings.installedNotRunnable")} · {copy.source}
            {copy.is_path_default && (
              <span className="text-muted-foreground">PATH</span>
            )}
            {copy.path === report.preferred_path && (
              <span className="text-primary">✓ CC Switch</span>
            )}
          </div>
          <div className="select-text break-all font-mono text-[11px] text-muted-foreground">
            {copy.path}
          </div>
          <div className="flex flex-wrap gap-1">
            {copy.path === report.preferred_path
              ? button("reset")
              : copy.runnable && button("select", copy.path)}
            {report.updatable_paths?.includes(copy.path) &&
              button("update", copy.path)}
            {report.removable_paths?.includes(copy.path) &&
              button("remove", copy.path)}
          </div>
        </div>
      ))}
      <div className="flex flex-wrap gap-1">
        {button("install")}
        {tool !== "hermes" && button("npm")}
      </div>
      {pending && (
        <div role="alert" className="mt-2 space-y-2 rounded-lg border p-2">
          <p className="break-all">
            {t("toolCopies." + pending.action)} · {pending.path ?? tool}
          </p>
          <div className="flex gap-2">
            <Button
              type="button"
              size="sm"
              disabled={busy || disabled}
              onClick={() => void run(pending.action, pending.path)}
            >
              {t("common.confirm")}
            </Button>
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => setPending(undefined)}
            >
              {t("common.cancel")}
            </Button>
          </div>
        </div>
      )}
    </details>
  );
}
