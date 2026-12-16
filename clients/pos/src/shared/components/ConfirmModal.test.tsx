import React from "react";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import ConfirmModal from "./ConfirmModal";

afterEach(cleanup);

describe("confirm dialog", () => {
  it("scrolls its contents and leaves the title and buttons outside the scroll", () => {
    render(
      <ConfirmModal
        open
        title="Void order H-101?"
        confirmText="Void"
        onConfirm={vi.fn()}
        onCancel={vi.fn()}
      >
        <p>Fifty reasons</p>
      </ConfirmModal>,
    );
    const scroller = screen
      .getByText("Fifty reasons")
      .closest(".overflow-y-auto");
    expect(scroller).not.toBeNull();
    expect(
      scroller?.contains(screen.getByRole("button", { name: "Void" })),
    ).toBe(false);
    expect(scroller?.contains(screen.getByRole("heading", { level: 2 }))).toBe(
      false,
    );
    expect(scroller?.parentElement?.className).toContain("max-h-full");
  });
});
