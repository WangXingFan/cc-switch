import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ProviderActions } from "@/components/providers/ProviderActions";

describe("native provider membership", () => {
  it.each(["dsh", "workbuddy"] as const)(
    "adds and removes %s without deleting its saved card",
    async (appId) => {
      const user = userEvent.setup();
      const props = {
        appId,
        isCurrent: false,
        onSwitch: vi.fn(),
        onRemoveFromConfig: vi.fn(),
        onEdit: vi.fn(),
        onDuplicate: vi.fn(),
        onDelete: vi.fn(),
      };
      const view = render(<ProviderActions {...props} isInConfig={false} />);
      await user.click(screen.getAllByRole("button")[0]);
      expect(props.onSwitch).toHaveBeenCalledOnce();
      view.rerender(<ProviderActions {...props} isInConfig />);
      await user.click(screen.getAllByRole("button")[0]);
      expect(props.onRemoveFromConfig).toHaveBeenCalledOnce();
      expect(props.onDelete).not.toHaveBeenCalled();
    },
  );
});
