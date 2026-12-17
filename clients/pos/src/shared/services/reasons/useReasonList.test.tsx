import React from "react";
import { cleanup, renderHook, waitFor } from "@testing-library/react";
import {
  QueryClient,
  QueryClientProvider,
  onlineManager,
} from "@tanstack/react-query";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const { scope, getReasonList } = vi.hoisted(() => ({
  scope: { businessId: "1" as string | null },
  getReasonList: vi.fn(),
}));

vi.mock("@voxire/api", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@voxire/api")>()),
  createOneKitClient: () => ({ getReasonList }),
  resolveTenantBusinessId: () => scope.businessId,
}));
vi.mock("../../hooks/usePosQueryScope", () => ({
  usePosQueryScope: () => ({ businessId: scope.businessId, locationId: 1 }),
}));

import { useReasonListStore } from "../../stores/reasonListStore";
import { useReasonList } from "./useReasonList";

/** A till that has just started: nothing read yet, only what it kept. */
function freshTill(): React.FC<{ children: React.ReactNode }> {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return ({ children }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
}

describe("useReasonList", () => {
  beforeEach(() => {
    getReasonList.mockReset();
    scope.businessId = "1";
    useReasonListStore.setState({ businessId: null, lists: {} });
  });

  afterEach(() => {
    cleanup();
    onlineManager.setOnline(true);
  });

  it("still offers the owner's list when the till starts again offline", async () => {
    getReasonList.mockResolvedValue({
      list: { kind: "cash", reasons: [{ label: "Bank run" }] },
    });
    const online = renderHook(() => useReasonList("cash"), {
      wrapper: freshTill(),
    });
    await waitFor(() => expect(online.result.current.list).toBeTruthy());
    online.unmount();

    onlineManager.setOnline(false);
    const offline = renderHook(() => useReasonList("cash"), {
      wrapper: freshTill(),
    });
    expect(offline.result.current.list?.reasons?.[0]?.label).toBe("Bank run");
    expect(offline.result.current.loading).toBe(false);

    // Another business on the same till is not offered it.
    scope.businessId = "2";
    offline.rerender();
    expect(offline.result.current.list).toBeUndefined();
  });

  it("says the list is missing when an offline till never read it", () => {
    onlineManager.setOnline(false);
    const { result } = renderHook(() => useReasonList("cash"), {
      wrapper: freshTill(),
    });
    expect(result.current).toEqual({
      list: undefined,
      loading: false,
      failed: true,
    });
  });

  it("does not keep an answer that comes back after the till changed business", async () => {
    let answer: (value: unknown) => void = () => undefined;
    getReasonList.mockReturnValueOnce(
      new Promise((resolve) => {
        answer = resolve;
      }),
    );
    renderHook(() => useReasonList("cash"), { wrapper: freshTill() });
    scope.businessId = "2";
    answer({ list: { kind: "cash", reasons: [{ label: "Of business 1" }] } });
    // The till asks again for the business it is on now.
    await waitFor(() => expect(getReasonList).toHaveBeenCalledTimes(2));
    expect(useReasonListStore.getState().lists).toEqual({});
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
