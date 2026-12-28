import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { NativeAppProviderForm } from "@/components/providers/forms/NativeAppProviderForm";

vi.mock("@/components/JsonEditor", () => ({
  default: ({
    value,
    onChange,
  }: {
    value: string;
    onChange: (value: string) => void;
  }) => (
    <textarea
      aria-label="Native configuration"
      value={value}
      onChange={(event) => onChange(event.target.value)}
    />
  ),
}));

describe("NativeAppProviderForm", () => {
  it("saves DSH provider credentials and models in the native profile format", async () => {
    const onSubmit = vi.fn();
    render(
      <NativeAppProviderForm
        appId="dsh"
        submitLabel="Save"
        onSubmit={onSubmit}
        onCancel={() => {}}
        initialData={{
          name: "Gateway",
          meta: {
            multiKeyConfig: {
              keys: ["another-key", "test-key"],
              strategy: "fixed",
              fixedIndex: 1,
            },
          },
          settingsConfig: {
            api: "anthropic-messages",
            options: {
              baseURL: "https://example.com",
              apiKey: "test-key",
              headers: { "X-Custom": "kept" },
            },
            models: {
              "test-model": {
                name: "Test model",
                reasoning: true,
                compat: { supportsTemperature: true },
                limit: { context: 200000, output: 8192 },
              },
            },
          },
        }}
        providerId="gateway"
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
    const values = onSubmit.mock.calls[0][0];
    expect(values.providerKey).toBe("gateway");
    expect(values.meta.multiKeyConfig).toMatchObject({
      keys: ["another-key", "test-key"],
      strategy: "fixed",
      fixedIndex: 1,
    });
    expect(JSON.parse(values.settingsConfig)).toMatchObject({
      api: "anthropic-messages",
      options: {
        baseURL: "https://example.com",
        apiKey: "test-key",
        headers: { "X-Custom": "kept" },
      },
      models: {
        "test-model": {
          reasoning: true,
          compat: { supportsTemperature: true },
          limit: { context: 200000, output: 8192 },
        },
      },
    });
  });

  it("preserves WorkBuddy per-model overrides while changing the shared endpoint", async () => {
    const onSubmit = vi.fn();
    render(
      <NativeAppProviderForm
        appId="workbuddy"
        providerId="gateway"
        submitLabel="Save"
        onSubmit={onSubmit}
        onCancel={() => {}}
        initialData={{
          name: "Gateway",
          settingsConfig: {
            url: "https://example.com/v1/chat/completions",
            apiKey: "test-key",
            models: [
              {
                id: "test-model",
                maxTokens: 4096,
                headers: { "X-Model": "kept" },
                thinking: { type: "enabled" },
              },
            ],
          },
        }}
      />,
    );
    fireEvent.change(screen.getByLabelText("完整请求地址"), {
      target: { value: "https://new.example.com/v1/chat/completions" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
    expect(JSON.parse(onSubmit.mock.calls[0][0].settingsConfig)).toMatchObject({
      url: "https://new.example.com/v1/chat/completions",
      models: [
        {
          id: "test-model",
          maxTokens: 4096,
          headers: { "X-Model": "kept" },
          thinking: { type: "enabled" },
        },
      ],
    });
  });
});
