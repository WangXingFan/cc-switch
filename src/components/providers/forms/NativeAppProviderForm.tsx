import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import JsonEditor from "@/components/JsonEditor";
import { piProviderPresets } from "@/config/piProviderPresets";
import { nativeAppPreset } from "@/config/nativeAppPresets";
import { normalizeMultiKeyConfigForSave } from "@/utils/providerConfigUtils";
import { ApiKeySection } from "./shared/ApiKeySection";
import type { ProviderFormProps } from "./ProviderForm";

type Model = {
  id: string;
  name?: string;
  context?: string;
  output?: string;
  reasoning?: boolean;
};

export function NativeAppProviderForm(props: ProviderFormProps) {
  const { t } = useTranslation();
  const dsh = props.appId === "dsh";
  const initial = props.initialData?.settingsConfig ?? {};
  const [base, setBase] = useState(initial);
  const options = (base.options ?? {}) as Record<string, string>;
  const wbModels = Array.isArray(base.models)
    ? (base.models as Record<string, unknown>[])
    : [];
  const [name, setName] = useState(props.initialData?.name ?? "");
  const [key, setKey] = useState(props.providerId ?? "");
  const [url, setUrl] = useState(
    dsh
      ? (options.baseURL ?? "")
      : String(initial.url ?? wbModels[0]?.url ?? ""),
  );
  const [apiKey, setApiKey] = useState(
    dsh
      ? (options.apiKey ?? "")
      : String(initial.apiKey ?? wbModels[0]?.apiKey ?? ""),
  );
  const [multiKeyConfig, setMultiKeyConfig] = useState(
    props.initialData?.meta?.multiKeyConfig,
  );
  const [api, setApi] = useState(String(initial.api ?? "openai-completions"));
  const [models, setModels] = useState<Model[]>(() => {
    if (dsh)
      return Object.entries((initial.models ?? {}) as Record<string, any>).map(
        ([id, m]) => ({
          id,
          name: m.name,
          context: String(m.limit?.context ?? ""),
          output: String(m.limit?.output ?? ""),
          reasoning: m.reasoning,
        }),
      );
    return wbModels.map((m) => ({
      id: String(m.id ?? ""),
      name: String(m.name ?? ""),
      context: String(m.maxInputTokens ?? ""),
      output: String(m.maxOutputTokens ?? ""),
      reasoning: m.supportsReasoning as boolean | undefined,
    }));
  });
  const [raw, setRaw] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    props.onSubmitReadyChange?.(true);
  }, [props.onSubmitReadyChange]);
  useEffect(() => {
    props.onSubmittingChange?.(busy);
  }, [busy, props.onSubmittingChange]);
  const build = () => {
    if (raw !== null) return JSON.parse(raw) as Record<string, unknown>;
    if (dsh)
      return {
        ...base,
        name,
        kind: "custom",
        enabled: true,
        api,
        options: { ...options, baseURL: url, apiKey },
        models: Object.fromEntries(
          models.map((m) => [
            m.id.trim(),
            {
              ...((base.models as Record<string, any> | undefined)?.[m.id] ??
                {}),
              name: m.name || m.id,
              limit: {
                context: Number(m.context) || 128000,
                output: Number(m.output) || 8192,
              },
              reasoning: !!m.reasoning,
              ...(m.reasoning === false ? { reasoningEfforts: false } : {}),
              modalities: (base.models as Record<string, any> | undefined)?.[
                m.id
              ]?.modalities ?? { input: ["text"], output: ["text"] },
            },
          ]),
        ),
      };
    return {
      ...base,
      url,
      apiKey,
      models: models.map((m) => ({
        ...wbModels.find((old) => old.id === m.id),
        id: m.id.trim(),
        vendor: name,
        ...(m.context ? { maxInputTokens: Number(m.context) } : {}),
        ...(m.output ? { maxOutputTokens: Number(m.output) } : {}),
        ...(m.reasoning !== undefined
          ? { supportsReasoning: m.reasoning }
          : {}),
        ...(m.name ? { name: m.name } : {}),
      })),
    };
  };
  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    try {
      if (!name.trim() || !key.trim())
        throw new Error(t("nativeApps.required", "请填写名称和供应商标识"));
      const config = build();
      const ids = models.map((m) => m.id.trim());
      if (
        raw === null &&
        (!ids.length ||
          ids.some((id) => !id) ||
          new Set(ids).size !== ids.length)
      )
        throw new Error(t("nativeApps.modelRequired", "请添加不重复的模型 ID"));
      setBusy(true);
      await props.onSubmit({
        name: name.trim(),
        settingsConfig: JSON.stringify(config),
        providerKey: key.trim(),
        presetCategory: "custom",
        notes: props.initialData?.notes,
        websiteUrl: props.initialData?.websiteUrl,
        meta: {
          ...props.initialData?.meta,
          multiKeyConfig: normalizeMultiKeyConfigForSave(multiKeyConfig),
        },
        icon: dsh ? "deepseek" : "workbuddy",
      });
    } catch (error) {
      toast.error(String(error instanceof Error ? error.message : error));
    } finally {
      setBusy(false);
    }
  };
  const patch = (index: number, change: Partial<Model>) =>
    setModels((old) =>
      old.map((m, i) => (i === index ? { ...m, ...change } : m)),
    );
  return (
    <form id="provider-form" onSubmit={submit} className="space-y-4">
      {!props.providerId && (
        <div className="space-y-2">
          <Label htmlFor="native-preset">
            {t("nativeApps.preset", "供应商预设")}
          </Label>
          <select
            id="native-preset"
            className="h-9 w-full rounded-md border bg-background px-3"
            defaultValue=""
            onChange={(event) => {
              const preset = piProviderPresets[Number(event.target.value)];
              if (!preset) return;
              const config = preset.settingsConfig;
              setBase(nativeAppPreset(preset, dsh ? "dsh" : "workbuddy"));
              setName(preset.name);
              setKey(
                (preset.providerKey || preset.name)
                  .toLowerCase()
                  .replace(/[^a-z0-9-]+/g, "-")
                  .replace(/^-|-$/g, ""),
              );
              setUrl(
                dsh
                  ? config.baseUrl
                  : `${config.baseUrl.replace(/\/$/, "")}/chat/completions`,
              );
              setApi(config.api);
              setApiKey(config.apiKey ?? "");
              setMultiKeyConfig(undefined);
              setModels(
                config.models.map((m) => ({
                  id: m.id,
                  name: m.name,
                  context: String(m.contextWindow ?? ""),
                  output: String(m.maxTokens ?? ""),
                  reasoning: m.reasoning,
                })),
              );
              setRaw(null);
            }}
          >
            <option value="">{t("nativeApps.custom", "自定义")}</option>
            {piProviderPresets.map(
              (p, i) =>
                (dsh
                  ? [
                      "openai-completions",
                      "openai-responses",
                      "anthropic-messages",
                    ].includes(p.settingsConfig.api)
                  : p.settingsConfig.api === "openai-completions") && (
                  <option key={i} value={i}>
                    {p.name}
                  </option>
                ),
            )}
          </select>
        </div>
      )}
      <div className="grid grid-cols-2 gap-3">
        <div className="space-y-2">
          <Label htmlFor="native-name">{t("provider.name", "名称")}</Label>
          <Input
            id="native-name"
            value={name}
            onChange={(e) => setName(e.target.value)}
            required
          />
        </div>
        <div className="space-y-2">
          <Label htmlFor="native-key">
            {t("nativeApps.providerKey", "供应商标识")}
          </Label>
          <Input
            id="native-key"
            value={key}
            disabled={!!props.providerId}
            onChange={(e) => setKey(e.target.value)}
            placeholder="my-provider"
            required
          />
        </div>
      </div>
      {raw === null && (
        <>
          {dsh && (
            <div className="space-y-2">
              <Label htmlFor="native-api">
                {t("nativeApps.protocol", "接口格式")}
              </Label>
              <select
                id="native-api"
                className="h-9 w-full rounded-md border bg-background px-3"
                value={api}
                onChange={(e) => setApi(e.target.value)}
              >
                <option value="openai-completions">
                  OpenAI Chat Completions
                </option>
                <option value="openai-responses">OpenAI Responses</option>
                <option value="anthropic-messages">Anthropic Messages</option>
              </select>
            </div>
          )}
          <div className="space-y-2">
            <Label htmlFor="native-url">
              {dsh ? "Base URL" : t("nativeApps.fullUrl", "完整请求地址")}
            </Label>
            <Input
              id="native-url"
              type="url"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              required
            />
          </div>
          <ApiKeySection
            appId={props.appId}
            providerId={props.providerId}
            value={apiKey}
            onChange={setApiKey}
            shouldShowLink={false}
            websiteUrl={props.initialData?.websiteUrl ?? ""}
            enableMultiKey
            multiKeyConfig={multiKeyConfig}
            onMultiKeyConfigChange={setMultiKeyConfig}
          />
          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <Label>{t("nativeApps.models", "模型")}</Label>
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => setModels((old) => [...old, { id: "" }])}
              >
                {t("nativeApps.addModel", "添加模型")}
              </Button>
            </div>
            {models.map((m, i) => (
              <div key={i} className="space-y-2 rounded-md border p-3">
                <div className="flex gap-2">
                  <Input
                    aria-label="Model ID"
                    placeholder="Model ID"
                    value={m.id}
                    onChange={(e) => patch(i, { id: e.target.value })}
                    required
                  />
                  <Input
                    aria-label={t("nativeApps.modelName", "显示名称")}
                    placeholder={t("nativeApps.modelName", "显示名称")}
                    value={m.name ?? ""}
                    onChange={(e) => patch(i, { name: e.target.value })}
                  />
                  <Button
                    type="button"
                    variant="ghost"
                    onClick={() =>
                      setModels((old) => old.filter((_, n) => n !== i))
                    }
                  >
                    {t("common.delete", "删除")}
                  </Button>
                </div>
                {dsh && (
                  <div className="flex items-center gap-2">
                    <Input
                      aria-label="Context window"
                      placeholder="128000"
                      value={m.context ?? ""}
                      onChange={(e) => patch(i, { context: e.target.value })}
                    />
                    <Input
                      aria-label="Max output tokens"
                      placeholder="8192"
                      value={m.output ?? ""}
                      onChange={(e) => patch(i, { output: e.target.value })}
                    />
                    <label className="flex shrink-0 gap-2 text-sm">
                      <input
                        type="checkbox"
                        checked={!!m.reasoning}
                        onChange={(e) =>
                          patch(i, { reasoning: e.target.checked })
                        }
                      />
                      {t("nativeApps.reasoning", "思考")}
                    </label>
                  </div>
                )}
              </div>
            ))}
          </div>
        </>
      )}
      <details
        onToggle={(event) => {
          if (event.currentTarget.open && raw === null)
            setRaw(JSON.stringify(build(), null, 2));
        }}
      >
        <summary className="cursor-pointer text-sm text-muted-foreground">
          {t("nativeApps.nativeConfig", "编辑原生配置（高级）")}
        </summary>
        {raw !== null && (
          <JsonEditor value={raw} onChange={setRaw} height="260px" />
        )}
      </details>
      {(props.showButtons ?? true) && (
        <div className="flex justify-end gap-2">
          <Button type="button" variant="outline" onClick={props.onCancel}>
            {t("common.cancel", "取消")}
          </Button>
          <Button type="submit" disabled={busy}>
            {props.submitLabel}
          </Button>
        </div>
      )}
    </form>
  );
}
