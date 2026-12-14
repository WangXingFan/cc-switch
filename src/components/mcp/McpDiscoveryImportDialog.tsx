import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import type { UnmanagedMcpServer } from "@/lib/api/mcp";
import { cn } from "@/lib/utils";

interface McpDiscoveryImportDialogProps {
  servers: UnmanagedMcpServer[];
  isImporting: boolean;
  onImport: (ids: string[]) => void;
  onClose: () => void;
}

export function McpDiscoveryImportDialog({
  servers,
  isImporting,
  onImport,
  onClose,
}: McpDiscoveryImportDialogProps) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<Set<string>>(
    () => new Set(servers.map((server) => server.id)),
  );

  const appLabel = (app: string) =>
    (
      ({
        claude: "Claude Code",
        codex: "Codex",
        gemini: "Gemini",
        grokbuild: "Grok Build",
        opencode: "OpenCode",
        hermes: "Hermes",
      }) as Record<string, string>
    )[app] ?? app;
  const normalized = query.trim().toLowerCase();
  const visible = servers.filter(
    (server) =>
      !normalized ||
      [server.id, ...server.apps.map(appLabel)].some((value) =>
        value.toLowerCase().includes(normalized),
      ),
  );

  const toggle = (id: string, checked: boolean) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (checked) next.add(id);
      else next.delete(id);
      return next;
    });

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !isImporting) onClose();
      }}
    >
      <DialogContent className="max-w-[560px]">
        <div className="flex shrink-0 flex-col gap-1">
          <DialogTitle className="text-base">
            {t("mcpPage.discovery.dialogTitle")}
          </DialogTitle>
          <DialogDescription className="text-xs text-muted-foreground">
            {t("mcpPage.discovery.dialogLead")}
          </DialogDescription>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          <Input
            className="flex-1"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder={t("mcpPage.discovery.searchPlaceholder")}
            aria-label={t("mcpPage.discovery.searchAria")}
          />
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() =>
              setSelected(new Set(servers.map((server) => server.id)))
            }
          >
            {t("mcpPage.discovery.selectAll")}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => setSelected(new Set())}
          >
            {t("mcpPage.discovery.selectNone")}
          </Button>
        </div>

        <ul className="m-0 max-h-[260px] min-h-0 list-none overflow-y-auto rounded-lg border border-border p-0">
          {visible.map((server, index) => {
            const id = `mcp-imp-${index}`;
            return (
              <li
                key={server.id}
                className={cn(
                  "flex items-center gap-2.5 py-2 pe-3 ps-3.5",
                  index > 0 && "border-t border-border",
                )}
              >
                <input
                  id={id}
                  type="checkbox"
                  className="h-4 w-4 accent-primary"
                  checked={selected.has(server.id)}
                  onChange={(event) => toggle(server.id, event.target.checked)}
                />
                <label htmlFor={id} className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate font-mono text-sm font-medium">
                    {server.id}
                  </span>
                  <span className="truncate text-xs text-muted-foreground">
                    {t("mcpPage.discovery.foundIn", {
                      apps: server.apps
                        .map(appLabel)
                        .join(t("mcpPage.listSeparator")),
                    })}
                  </span>
                </label>
              </li>
            );
          })}
        </ul>

        <div className="flex shrink-0 justify-end gap-2 pt-1">
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={isImporting}
            onClick={onClose}
          >
            {t("common.cancel")}
          </Button>
          <Button
            type="button"
            variant="default"
            size="sm"
            disabled={selected.size === 0 || isImporting}
            onClick={() =>
              onImport(
                servers
                  .map((server) => server.id)
                  .filter((id) => selected.has(id)),
              )
            }
          >
            {t("mcpPage.discovery.submit", { count: selected.size })}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
