import React from "react";
import { renderHook, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { beforeEach, describe, expect, it, vi } from "vitest";

const { scope, getReasonList } = vi.hoisted(() => ({
  scope: { businessId: "1" as string | null },
  getReasonList: vi.fn(),
}));

vi.mock("@voxire/api", () => ({
  createOneKitClient: () => ({ getReasonList }),
}));
vi.mock("../../hooks/usePosQueryScope", () => ({
  usePosQueryScope: () => ({ businessId: scope.businessId, locationId: 1 }),
}));

import { useReasonList } from "./useReasonList";

describe("useReasonList", () => {
  beforeEach(() => {
    getReasonList.mockReset();
    scope.businessId = "1";
  });

  it("never offers one business's reasons to another on the same till", async () => {
    getReasonList.mockImplementation(() =>
      Promise.resolve({
        list: {
          kind: "void",
          reasons: [{ label: `Reason of business ${scope.businessId}` }],
        },
      }),
    );
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const wrapper = ({
      children,
    }: {
      children: React.ReactNode;
    }): React.ReactElement => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    const { result, rerender } = renderHook(() => useReasonList("void"), {
      wrapper,
    });
    await waitFor(() =>
      expect(result.current.list?.reasons?.[0]?.label).toBe(
        "Reason of business 1",
      ),
    );

    scope.businessId = "10";
    rerender();
    await waitFor(() =>
      expect(result.current.list?.reasons?.[0]?.label).toBe(
        "Reason of business 10",
      ),
    );
    expect(getReasonList).toHaveBeenCalledTimes(2);
  });

  it("reports a failure when the answer carries no list", async () => {
    getReasonList.mockResolvedValue({});
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    const wrapper = ({
      children,
    }: {
      children: React.ReactNode;
    }): React.ReactElement => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    const { result } = renderHook(() => useReasonList("refund"), { wrapper });
    // The hook tries once more before giving up, about a second later.
    await waitFor(() => expect(result.current.failed).toBe(true), {
      timeout: 4000,
    });
    expect(getReasonList).toHaveBeenCalledTimes(2);
    expect(result.current.list).toBeUndefined();
  });
});
