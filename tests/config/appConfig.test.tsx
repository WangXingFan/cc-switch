import { describe, expect, it } from "vitest";
import { isAdditiveAppId, isProxyAppId } from "@/config/appConfig";

describe("appConfig provider lifecycle", () => {
  it("offers routing for native clients and keeps Grok Build direct", () => {
    expect(isProxyAppId("dsh")).toBe(true);
    expect(isProxyAppId("workbuddy")).toBe(true);
    expect(isProxyAppId("grokbuild")).toBe(false);
  });

  it.each(["opencode", "openclaw", "hermes", "pi", "dsh", "workbuddy"])(
    "classifies %s as additive",
    (appId) => {
      expect(isAdditiveAppId(appId)).toBe(true);
    },
  );

  it.each(["claude", "claude-desktop", "codex", "gemini", "grokbuild"])(
    "does not classify %s as additive",
    (appId) => {
      expect(isAdditiveAppId(appId)).toBe(false);
    },
  );
});
