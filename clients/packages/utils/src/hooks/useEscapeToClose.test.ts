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
    renderHook(() => useEscapeToClose(true, onClose, { current: null }));
    press("Escape");
    expect(onClose).toHaveBeenCalledOnce();
    expect(outer).not.toHaveBeenCalled();
  });

  it("leaves other keys alone", () => {
    const onClose = vi.fn();
    renderHook(() => useEscapeToClose(true, onClose, { current: null }));
    press("Enter");
    expect(onClose).not.toHaveBeenCalled();
    expect(outer).toHaveBeenCalledOnce();
  });

  it("does nothing while closed, and after it is unmounted", () => {
    const onClose = vi.fn();
    const { rerender, unmount } = renderHook(
      ({ open }) => useEscapeToClose(open, onClose, { current: null }),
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

  it("closes only the last one opened when two are open", () => {
    const first = vi.fn();
    const second = vi.fn();
    renderHook(() => useEscapeToClose(true, first, { current: null }));
    const top = renderHook(() =>
      useEscapeToClose(true, second, { current: null }),
    );
    press("Escape");
    expect(second).toHaveBeenCalledOnce();
    expect(first).not.toHaveBeenCalled();
    top.unmount();
    press("Escape");
    expect(first).toHaveBeenCalledOnce();
  });

  it("leaves Escape to a dialog opened on top of it", () => {
    document.body.innerHTML = `
      <div role="dialog"><div id="picker"></div></div>
      <div role="dialog"><button id="answer">Keep</button></div>`;
    const onClose = vi.fn();
    const picker = { current: document.getElementById("picker") };
    renderHook(() => useEscapeToClose(true, onClose, picker));
    document.getElementById("answer")?.focus();
    press("Escape");
    expect(onClose).not.toHaveBeenCalled();
    expect(outer).toHaveBeenCalledOnce();
    document.body.innerHTML = "";
  });
});
