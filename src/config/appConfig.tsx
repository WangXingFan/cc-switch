import React from "react";
import type { AppId } from "@/lib/api/types";
import type { VisibleApps } from "@/types";
import {
  ClaudeIcon,
  CodexIcon,
  GeminiIcon,
  
} from "@/components/BrandIcons";
import { ProviderIcon } from "@/components/ProviderIcon";

export interface AppConfig {
  label: string;
  icon: React.ReactNode;
  activeClass: string;
  badgeClass: string;
}

export const APP_IDS: AppId[] = ["claude", "codex", "dsh", "workbuddy"];
export const DEFAULT_VISIBLE_APPS: VisibleApps = {
  claude: true,
  codex: true,
  dsh: true,
  workbuddy: true,
};
export const SKILLS_APP_IDS = APP_IDS;
export const FAILOVER_APP_IDS = ["claude", "codex"] as const;
export type ProxyAppId = AppId;
export const PROXY_APP_IDS = APP_IDS;
export function supportsFailover(appId: string): boolean {
  return FAILOVER_APP_IDS.some((id) => id === appId);
}
export function isProxyAppId(appId: string): appId is ProxyAppId {
  return APP_IDS.some(id=>id===appId);
}
export type AdditiveAppId = "dsh" | "workbuddy";
export const ADDITIVE_APP_IDS: AdditiveAppId[]=["dsh","workbuddy"];
export function isAdditiveAppId(appId: string): appId is AdditiveAppId {
  return appId === "dsh" || appId === "workbuddy";
}
export type McpAppId = AppId;
export const MCP_APP_IDS = APP_IDS;
export const isMcpAppId = isProxyAppId;
export function usesEditorView(appId: AppId): boolean {
  return appId === "claude" || appId === "codex";
}
export const APP_ICON_MAP: Record<AppId, AppConfig> = {
  claude: {
    label: "Claude",
    icon: <ClaudeIcon size={14} />,
    activeClass:
      "bg-orange-500/10 ring-1 ring-orange-500/20 hover:bg-orange-500/20 text-orange-600 dark:text-orange-400",
    badgeClass:
      "bg-orange-500/10 text-orange-700 dark:text-orange-300 hover:bg-orange-500/20 border-0 gap-1.5",
  },
  
  codex: {
    label: "Codex",
    icon: <CodexIcon size={14} />,
    activeClass:
      "bg-green-500/10 ring-1 ring-green-500/20 hover:bg-green-500/20 text-green-600 dark:text-green-400",
    badgeClass:
      "bg-green-500/10 text-green-700 dark:text-green-300 hover:bg-green-500/20 border-0 gap-1.5",
  },
  
  
  
  
  
  dsh: {
    label: "DeepSeek Harness",
    icon: <ProviderIcon icon="deepseek" name="DeepSeek Harness" size={14} />,
    activeClass: "bg-blue-500/10 text-blue-600",
    badgeClass: "bg-blue-500/10 text-blue-600",
  },
  workbuddy: {
    label: "WorkBuddy",
    icon: <ProviderIcon icon="workbuddy" name="WorkBuddy" size={14} />,
    activeClass: "bg-cyan-500/10 text-cyan-600",
    badgeClass: "bg-cyan-500/10 text-cyan-600",
  },
  
};

export function getAppLabel(appId: string): string {
  return APP_ICON_MAP[appId as AppId]?.label ?? appId;
}
