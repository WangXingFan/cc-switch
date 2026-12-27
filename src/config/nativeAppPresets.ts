import type { PiProviderPreset, PiPresetModel } from "./piProviderPresets";

const DSH_COMPAT: Record<string, readonly string[]> = {
  "openai-completions": [
    "supportsStore",
    "supportsDeveloperRole",
    "supportsReasoningEffort",
    "supportsUsageInStreaming",
    "supportsFinishReason",
    "maxTokensField",
    "requiresToolResultName",
    "requiresAssistantAfterToolResult",
    "requiresThinkingAsText",
    "requiresReasoningContentOnAssistantMessages",
    "thinkingFormat",
    "chatTemplateKwargs",
    "chatTemplateArgs",
    "supportsThinkingTokenBudget",
    "thinkingTokenBudgetField",
    "vllmPriority",
    "supportsStrictMode",
    "cacheControlFormat",
    "supportsLongCacheRetention",
  ],
  "openai-responses": [
    "supportsDeveloperRole",
    "supportsMaxOutputTokens",
    "supportsStrictMode",
    "supportsLongCacheRetention",
  ],
  "anthropic-messages": [
    "supportsEagerToolInputStreaming",
    "supportsLongCacheRetention",
    "supportsCacheControlOnTools",
    "supportsTemperature",
    "forceAdaptiveThinking",
    "allowEmptySignature",
    "supportsStrictTools",
  ],
};

function compat(api: string, value: unknown) {
  return Object.fromEntries(
    Object.entries((value ?? {}) as Record<string, unknown>).filter(([key]) =>
      DSH_COMPAT[api]?.includes(key),
    ),
  );
}

export function dshReasoningEfforts(model: PiPresetModel) {
  if (!model.reasoning) return false;
  const defaults = {
    off: null,
    minimal: "minimal",
    low: "low",
    medium: "medium",
    high: "high",
  };
  return Object.fromEntries(
    Object.entries({ ...defaults, ...model.thinkingLevelMap }).filter(
      ([level, value]) =>
        value !== null ||
        (level === "off" && model.thinkingLevelMap?.off === undefined),
    ),
  );
}

/** Native-only settings for the two clients; other applications keep their own presets. */
export function nativeAppPreset(
  preset: PiProviderPreset,
  app: "dsh" | "workbuddy",
): Record<string, any> {
  const config = preset.settingsConfig;
  if (app === "dsh")
    return {
      name: preset.name,
      kind: "custom",
      enabled: true,
      api: config.api,
      compat: compat(config.api, config.compat),
      options: {
        baseURL: config.baseUrl,
        apiKey: config.apiKey,
        ...(config.headers ? { headers: config.headers } : {}),
      },
      models: Object.fromEntries(
        config.models.map((model) => [
          model.id,
          {
            name: model.name,
            modalities: { input: model.input, output: ["text"] },
            limit: { context: model.contextWindow, output: model.maxTokens },
            compat: compat(config.api, model.compat),
            reasoning: !!model.reasoning,
            reasoningEfforts: dshReasoningEfforts(model),
          },
        ]),
      ),
    };
  return {
    vendor: preset.name,
    url: `${config.baseUrl.replace(/\/$/, "")}/chat/completions`,
    apiKey: config.apiKey,
    ...(config.headers ? { headers: config.headers } : {}),
    models: config.models.map((model) => ({
      id: model.id,
      maxInputTokens: model.contextWindow,
      maxOutputTokens: model.maxTokens,
      supportsToolCall: true,
      supportsImages: model.input.includes("image"),
      supportsReasoning: !!model.reasoning,
      ...(model.thinkingLevelMap
        ? { thinkingLevelMap: model.thinkingLevelMap }
        : {}),
    })),
  };
}
