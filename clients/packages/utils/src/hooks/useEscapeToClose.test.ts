import { describe, it, expect, vi, afterEach } from "vitest";
import { renderHook } from "@testing-library/react";
import { useEscapeToClose } from "./useEscapeToClose";

const press = (key: string): KeyboardEvent => {
  const event = new KeyboardEvent("keydown", {
    key,
    bubbles: true,
    cancelable: true,
  });
  document.body.dispatchEvent(event);
  return event;
};

describe("useEscapeToClose", () => {
  const outer = vi.fn();
  document.addEventListener("keydown", outer, true);
  afterEach(() => outer.mockClear());

  it("closes on Escape and keeps the key from everything around it", () => {
    const onClose = vi.fn();
    renderHook(() => useEscapeToClose(true, onClose));
    press("Escape");
    expect(onClose).toHaveBeenCalledOnce();
    expect(outer).not.toHaveBeenCalled();
  });

  it("leaves other keys alone", () => {
    const onClose = vi.fn();
    renderHook(() => useEscapeToClose(true, onClose));
    press("Enter");
    expect(onClose).not.toHaveBeenCalled();
    expect(outer).toHaveBeenCalledOnce();
  });

  it("does nothing while closed, and after it is unmounted", () => {
    const onClose = vi.fn();
    const { rerender, unmount } = renderHook(
      ({ open }) => useEscapeToClose(open, onClose),
      {
        initialProps: { open: false },
      },
    );
    press("Escape");
    expect(onClose).not.toHaveBeenCalled();
    rerender({ open: true });
    unmount();
    press("Escape");
    expect(onClose).not.toHaveBeenCalled();
    expect(outer).toHaveBeenCalledTimes(2);
  });
});
