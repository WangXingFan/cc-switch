import { isManualIdle, useQuotaPolicy, type QuotaPolicy } from "./quotaPolicy";
import { useRef } from "react";
import {
  notifyManager,
  queryOptions,
  useQuery,
  useQueryClient,
  type QueryClient,
  type UseQueryResult,
} from "@tanstack/react-query";
import { authApi } from "@/lib/api/auth";
import { subscriptionApi } from "@/lib/api/subscription";
import type { AppId } from "@/lib/api/types";
import type { ProviderMeta } from "@/types";
import type {
  AgyAccountQuota,
  SubscriptionQuota,
} from "@/types/subscription";
import type { ManagedAuthStatus } from "@/lib/api/auth";
import { resolveManagedAccountId } from "@/lib/authBinding";
import { PROVIDER_TYPES } from "@/config/constants";
import { resolveDisplayUsage, type LastGoodSnapshot } from "./queries";
import { extractErrorMessage } from "@/utils/errorUtils";

const REFETCH_INTERVAL = 5 * 60 * 1000; // 5 minutes

export const subscriptionKeys = {
  all: ["subscription"] as const,
  quota: (appId: AppId) => [...subscriptionKeys.all, "quota", appId] as const,
};

export const agyAuthStatusQuery = queryOptions<ManagedAuthStatus>({
  queryKey: ["managed-auth-status", "agy_oauth"],
  queryFn: () => authApi.authGetStatus("agy_oauth"),
  staleTime: 30_000,
  refetchOnWindowFocus: "always",
});

export async function invalidateAgyQuotaCaches(
  queryClient: QueryClient,
  currentAccountId?: string | null,
) {
  notifyManager.batch(() => {
    const queries = queryClient.getQueryCache().findAll({
      queryKey: ["agy_oauth", "quota"],
      predicate: (query) =>
        (query.state.data as SubscriptionQuota | undefined)
          ?.credentialStatus === "not_found",
    });
    for (const query of queries) {
      query.reset();
    }
  });
  const tasks = [
    queryClient.invalidateQueries({ queryKey: subscriptionKeys.quota("agy") }),
    queryClient.invalidateQueries({ queryKey: ["agy_oauth", "last_quota"] }),
  ];
  if (currentAccountId === undefined) {
    tasks.push(
      queryClient.invalidateQueries({ queryKey: ["agy_oauth", "quota"] }),
    );
  } else {
    tasks.push(
      queryClient.invalidateQueries({
        queryKey: ["agy_oauth", "quota"],
        predicate: (query) => query.queryKey[2] !== currentAccountId,
        refetchType: "none",
      }),
    );
    if (currentAccountId) {
      tasks.push(
        queryClient.invalidateQueries({
          queryKey: ["agy_oauth", "quota", currentAccountId],
        }),
      );
    }
  }
  await Promise.all(tasks);
}

/**
 * Refresh the actual agy login and every Antigravity quota: only the account agy is
 * signed in with can be queried, so a switch changes which one shows live numbers.
 */
export async function invalidateAgyLoginCaches(
  queryClient: QueryClient,
  options?: { awaitQuota?: boolean },
) {
  await queryClient.invalidateQueries({
    queryKey: agyAuthStatusQuery.queryKey,
  });
  const statusState = queryClient.getQueryState<ManagedAuthStatus>(
    agyAuthStatusQuery.queryKey,
  );
  const currentAccountId =
    statusState && !statusState.isInvalidated
      ? (statusState.data?.default_account_id ?? null)
      : undefined;
  const quotaInvalidation = invalidateAgyQuotaCaches(
    queryClient,
    currentAccountId,
  );
  if (options?.awaitQuota !== false) {
    await quotaInvalidation;
  } else {
    void quotaInvalidation.catch(() => undefined);
  }
}

const inFlightAgyFocusStatusSync = new WeakMap<QueryClient, Promise<void>>();

export async function syncAgyLoginOnWindowFocus(queryClient: QueryClient) {
  const inFlight = inFlightAgyFocusStatusSync.get(queryClient);
  if (inFlight) {
    await inFlight;
    return;
  }

  let shouldInvalidateQuotas = false;
  let nextAccountId: string | null = null;
  const statusSync = (async () => {
    const previous = queryClient.getQueryData<ManagedAuthStatus>(
      agyAuthStatusQuery.queryKey,
    );
    await queryClient.invalidateQueries({
      queryKey: agyAuthStatusQuery.queryKey,
    });
    const nextState = queryClient.getQueryState<ManagedAuthStatus>(
      agyAuthStatusQuery.queryKey,
    );
    if (
      previous !== undefined &&
      nextState &&
      !nextState.isInvalidated &&
      nextState.data !== undefined &&
      previous.default_account_id !== nextState.data.default_account_id
    ) {
      shouldInvalidateQuotas = true;
      nextAccountId = nextState.data.default_account_id ?? null;
    }
  })().finally(() => {
    if (inFlightAgyFocusStatusSync.get(queryClient) === statusSync) {
      inFlightAgyFocusStatusSync.delete(queryClient);
    }
  });

  inFlightAgyFocusStatusSync.set(queryClient, statusSync);
  await statusSync;
  if (shouldInvalidateQuotas) {
    await invalidateAgyQuotaCaches(queryClient, nextAccountId);
  }
}

/**
 * reject 且无可展示值时的失败占位：首次查询就失败（data 为 undefined），或
 * react-query 保留的旧成功已超出 keep-last-good 窗口——合成一个失败结果，让
 * 订阅视图仍渲染「查询失败」+ 刷新按钮，而不是 footer 整体消失、无从手动重查。
 */
const QUERY_REJECTED_PLACEHOLDER: SubscriptionQuota = {
  tool: "",
  credentialStatus: "valid",
  credentialMessage: null,
  success: false,
  tiers: [],
  extraUsage: null,
  error: null,
  queriedAt: null,
};

/**
 * Keep-last-good：与 useUsageQuery 同一策略（resolveDisplayUsage）。
 *
 * 后端对纯传输失败（网络/超时/读体中断）已 reject——react-query 保留上次 data
 * 并触发 retry，但那份 data 是陈旧的：以 `rejected` 标志交给 resolveDisplayUsage
 * 按同一窗口处理（窗口内继续展示，超窗透出失败），与仍以 `Ok(success:false)`
 * 返回的瞬时失败（HTTP 5xx/429）行为一致。确定性失败（过期/鉴权/解析）不掩盖，
 * 立即透出。
 *
 * `scopeKey` 标识查询身份（appId / 绑定的账号 id）：身份变化时丢弃旧快照，
 * 避免用上一个账号的额度掩盖新账号的瞬时失败。
 */
function useQuotaKeepLastGood<T extends SubscriptionQuota>(
  query: UseQueryResult<T>,
  scopeKey: string,
  policy: QuotaPolicy,
) {
  const lastGoodRef = useRef<{
    key: string;
    snap: LastGoodSnapshot<T> | null;
  }>({ key: scopeKey, snap: null });
  if (lastGoodRef.current.key !== scopeKey) {
    lastGoodRef.current = { key: scopeKey, snap: null };
  }
  if (query.data === undefined && query.dataUpdatedAt === 0 && !query.isError) {
    lastGoodRef.current.snap = null;
  }
  const { data, lastGood } = resolveDisplayUsage(
    query.data,
    query.dataUpdatedAt,
    lastGoodRef.current.snap,
    Date.now(),
    { rejected: query.isError },
  );
  lastGoodRef.current.snap = lastGood;
  return {
    ...query,
    manualIdle: isManualIdle(policy, query),
    data:
      data ??
      (query.isError
        ? ({
            ...QUERY_REJECTED_PLACEHOLDER,
            error: extractErrorMessage(query.error) || null,
          } as T)
        : undefined),
  };
}

export function useSubscriptionQuota(
  appId: AppId,
  enabled: boolean,
  autoQuery = false,
  autoQueryIntervalMinutes = 5,
) {
  const policy = useQuotaPolicy();
  const refetchInterval =
    policy.autoAllowed && autoQuery && autoQueryIntervalMinutes > 0
      ? Math.max(autoQueryIntervalMinutes, 1) * 60 * 1000
      : false;

  const query = useQuery({
    queryKey: subscriptionKeys.quota(appId),
    queryFn: () => subscriptionApi.getQuota(appId),
    enabled:
      policy.autoAllowed &&
      enabled &&
      ["claude", "codex", "gemini", "grokbuild"].includes(appId),
    refetchInterval,
    refetchIntervalInBackground: Boolean(refetchInterval),
    refetchOnWindowFocus: Boolean(refetchInterval),
    staleTime:
      autoQueryIntervalMinutes > 0
        ? Math.max(autoQueryIntervalMinutes, 1) * 60 * 1000
        : REFETCH_INTERVAL,
    retry: 1,
  });

  return useQuotaKeepLastGood(query, appId, policy);
}

export interface UseCodexOauthQuotaOptions {
  enabled?: boolean;
  /** 是否启用自动轮询与窗口 focus 重取 */
  autoQuery?: boolean;
  autoQueryIntervalMinutes?: number;
}

/**
 * Codex OAuth 订阅额度查询 hook（按账号 ID）
 *
 * 直接以 cc-switch 自管的 ChatGPT 账号 ID 查询额度，供认证中心里逐个账号
 * 展示用量时复用。Query key 与 `useCodexOauthQuota` 一致，绑定到同一账号的
 * 供应商卡片与账号列表会自动去重共享同一份请求缓存。
 * accountId 为 null 时使用 "default" 占位，让后端 fallback 到默认账号。
 */
export function useCodexOauthQuotaByAccountId(
  accountId: string | null,
  options: UseCodexOauthQuotaOptions = {},
) {
  const {
    enabled = true,
    autoQuery = false,
    autoQueryIntervalMinutes = 5,
  } = options;
  const policy = useQuotaPolicy();
  const refetchInterval =
    policy.autoAllowed && autoQuery && autoQueryIntervalMinutes > 0
      ? Math.max(autoQueryIntervalMinutes, 1) * 60 * 1000
      : false;
  const query = useQuery({
    queryKey: ["codex_oauth", "quota", accountId ?? "default"],
    queryFn: () => subscriptionApi.getCodexOauthQuota(accountId),
    enabled: policy.autoAllowed && enabled,
    refetchInterval,
    refetchIntervalInBackground: Boolean(refetchInterval),
    refetchOnWindowFocus: Boolean(refetchInterval),
    staleTime:
      autoQueryIntervalMinutes > 0
        ? Math.max(autoQueryIntervalMinutes, 1) * 60 * 1000
        : REFETCH_INTERVAL,
    retry: 1,
  });

  return useQuotaKeepLastGood(query, accountId ?? "default", policy);
}

let agyForceRefreshEpoch = 0;

/** 授权中心「全部刷新」时调用：让下一次 Antigravity 额度重查跳过后端短时缓存。 */
export function markAgyQuotaForceRefresh() {
  agyForceRefreshEpoch += 1;
}

/**
 * Codex OAuth (ChatGPT Plus/Pro 反代) 订阅额度查询 hook
 *
 * 与 `useSubscriptionQuota` 平行：数据走 cc-switch 自管的 OAuth token，
 * 而不是 Codex CLI 的 ~/.codex/auth.json。账号 ID 从供应商 meta 的
 * authBinding 中解析，再委托给 `useCodexOauthQuotaByAccountId`。
 */
export function useCodexOauthQuota(
  meta: ProviderMeta | undefined,
  options: UseCodexOauthQuotaOptions = {},
) {
  const accountId = resolveManagedAccountId(meta, PROVIDER_TYPES.CODEX_OAUTH);
  return useCodexOauthQuotaByAccountId(accountId, options);
}

/**
 * xAI OAuth (SuperGrok 反代) 订阅额度查询 hook
 *
 * 与 `useCodexOauthQuota` 平行：数据走 cc-switch 自管的 xAI OAuth token，
 * 而不是 Grok CLI 的 ~/.grok/auth.json；后端复用同一个 grok.com 账单端点，
 * 因此与 Grok Build 分区的官方订阅显示同一份额度。
 */
export function useXaiOauthQuota(
  meta: ProviderMeta | undefined,
  options: UseCodexOauthQuotaOptions = {},
) {
  const { enabled = true } = options;
  const policy = useQuotaPolicy();
  const autoQuery = policy.autoAllowed && (options.autoQuery ?? false);
  const accountId = resolveManagedAccountId(meta, PROVIDER_TYPES.XAI_OAUTH);
  const query = useQuery({
    queryKey: ["xai_oauth", "quota", accountId ?? "default"],
    queryFn: () => subscriptionApi.getXaiOauthQuota(accountId),
    enabled: policy.autoAllowed && enabled,
    refetchInterval: autoQuery ? REFETCH_INTERVAL : false,
    refetchIntervalInBackground: autoQuery,
    refetchOnWindowFocus: autoQuery,
    staleTime: REFETCH_INTERVAL,
    retry: 1,
  });

  return useQuotaKeepLastGood(query, accountId ?? "default", policy);
}

function autoRefetch(
  autoQuery: boolean,
  minutes: number,
): {
  refetchInterval: number | false;
  refetchIntervalInBackground: boolean;
  refetchOnWindowFocus: boolean;
} {
  const refetchInterval =
    autoQuery && minutes > 0 ? Math.max(minutes, 1) * 60 * 1000 : false;
  return {
    refetchInterval,
    refetchIntervalInBackground: Boolean(refetchInterval),
    refetchOnWindowFocus: Boolean(refetchInterval),
  };
}

function agyAutoReuseSecs(
  autoQuery: boolean,
  autoQueryIntervalMinutes: number,
): number | undefined {
  if (!autoQuery || autoQueryIntervalMinutes <= 0) return undefined;
  const secs = Math.round(Math.max(autoQueryIntervalMinutes, 1) * 60);
  return secs < REFETCH_INTERVAL / 1000 ? secs : undefined;
}

function agyQuotaStaleTime(
  maxAge: number,
  {
    data,
    dataUpdatedAt,
  }: { data: SubscriptionQuota | undefined; dataUpdatedAt: number },
  ignoreOlderThanMs?: number,
) {
  const queriedAt = data?.queriedAt;
  if (!queriedAt || queriedAt >= dataUpdatedAt) {
    return maxAge;
  }
  const ageAtFetch = dataUpdatedAt - queriedAt;
  if (ignoreOlderThanMs !== undefined && ageAtFetch >= ignoreOlderThanMs) {
    return maxAge;
  }
  return Math.max(0, maxAge - ageAtFetch);
}

/**
 * Antigravity account quota. The currently signed-in agy account queries agy
 * `/usage`; other accounts return their last saved snapshot.
 */
export function useAgyAccountQuota(
  accountId: string,
  options: UseCodexOauthQuotaOptions = {},
) {
  const {
    enabled = true,
    autoQuery = false,
    autoQueryIntervalMinutes = 5,
  } = options;
  const force = useRef(false);
  const queryClient = useQueryClient();
  const queryKey = ["agy_oauth", "quota", accountId] as const;
  const seenForceEpoch = useRef(agyForceRefreshEpoch);
  const policy = useQuotaPolicy();
  const autoAllowed = policy.autoAllowed;
  const maxAgeSecs = agyAutoReuseSecs(
    autoAllowed && autoQuery,
    autoQueryIntervalMinutes,
  );
  const staleMs =
    autoQueryIntervalMinutes > 0
      ? Math.max(autoQueryIntervalMinutes, 1) * 60 * 1000
      : REFETCH_INTERVAL;
  const query = useQuery<AgyAccountQuota>({
    queryKey,
    queryFn: async ({ signal }) => {
      const skipCache =
        force.current || seenForceEpoch.current !== agyForceRefreshEpoch;
      force.current = false;
      seenForceEpoch.current = agyForceRefreshEpoch;
      const quota =
        !skipCache && maxAgeSecs !== undefined
          ? await subscriptionApi.getAgyAccountQuota(
              accountId,
              false,
              maxAgeSecs,
            )
          : await subscriptionApi.getAgyAccountQuota(accountId, skipCache);
      if (quota.success && quota.tiers.length > 0 && !signal.aborted) {
        const { gatewayInUse: _gatewayInUse, ...snapshot } = quota;
        const isNewerSnapshot = (
          previous: SubscriptionQuota | null | undefined,
        ) =>
          Boolean(
            previous?.success &&
              previous.tiers.length > 0 &&
              previous.queriedAt != null &&
              snapshot.queriedAt != null &&
              previous.queriedAt > snapshot.queriedAt,
          );
        const currentStored =
          queryClient.getQueryData<SubscriptionQuota | null>([
            "agy_oauth",
            "last_quota",
            accountId,
          ]);
        if (!isNewerSnapshot(currentStored)) {
          await queryClient.cancelQueries({
            queryKey: ["agy_oauth", "last_quota", accountId],
          });
          if (!signal.aborted) {
            queryClient.setQueryData<SubscriptionQuota | null>(
              ["agy_oauth", "last_quota", accountId],
              (previous) =>
                previous && isNewerSnapshot(previous) ? previous : snapshot,
            );
          }
        }
      }
      return quota;
    },
    enabled: autoAllowed && enabled,
    ...autoRefetch(autoAllowed && autoQuery, autoQueryIntervalMinutes),
    staleTime: ({ state }) => {
      if (state.data?.credentialStatus === "not_found") {
        return 0;
      }
      if (state.data?.gatewayInUse) {
        return staleMs;
      }
      const authStatus = queryClient.getQueryData<ManagedAuthStatus>(
        agyAuthStatusQuery.queryKey,
      );
      if (authStatus != null && authStatus.default_account_id !== accountId) {
        return staleMs;
      }
      return agyQuotaStaleTime(staleMs, state, REFETCH_INTERVAL);
    },
    retry: false,
  });

  const keepLastGood = useQuotaKeepLastGood(query, accountId, policy);
  const refetch: typeof query.refetch = (refetchOptions) => {
    void queryClient.cancelQueries({ queryKey, exact: true });
    force.current = true;
    return query.refetch(refetchOptions);
  };

  return { ...keepLastGood, refetch };
}

export function useAgyAccountLastQuota(accountId: string, enabled = true) {
  return useQuery({
    queryKey: ["agy_oauth", "last_quota", accountId],
    queryFn: () => subscriptionApi.getAgyAccountLastQuota(accountId),
    enabled: Boolean(accountId) && enabled,
    staleTime: 0,
    refetchOnWindowFocus: false,
    retry: false,
  });
}
