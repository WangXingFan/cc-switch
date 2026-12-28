import { describe, expect, it } from "vitest";
import { isAdditiveAppId, isProxyAppId } from "@/config/appConfig";

describe("appConfig provider lifecycle", () => {
  it.each(["dsh", "workbuddy"])(
    "classifies %s as additive",
    (appId) => {
      expect(isProxyAppId(appId)).toBe(true);
      expect(isAdditiveAppId(appId)).toBe(true);
    },
  );

  it.each(["claude","codex"])(
    "does not classify %s as additive",
    (appId) => {
      expect(isProxyAppId(appId)).toBe(true);
      expect(isAdditiveAppId(appId)).toBe(false);
    },
  );
});
