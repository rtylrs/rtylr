import React from "react";
import { describe, it, expect } from "vitest";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { Tooltip } from "../index";

function renderTooltip(props: { disabled?: boolean } = {}) {
  render(
    <Tooltip content="Helpful hint" {...props}>
      Trigger
    </Tooltip>,
  );
  return screen.getByText("Trigger");
}

describe("Tooltip", () => {
  it("renders no tooltip until the trigger is hovered or focused", () => {
    const trigger = renderTooltip();

    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
    expect(trigger).not.toHaveAttribute("aria-describedby");
  });

  it("describes the trigger while hovered and hides on mouse leave", () => {
    const trigger = renderTooltip();

    fireEvent.mouseEnter(trigger);
    expect(screen.getByRole("tooltip")).toHaveTextContent("Helpful hint");
    expect(trigger).toHaveAccessibleDescription("Helpful hint");

    fireEvent.mouseLeave(trigger);
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
    expect(trigger).not.toHaveAttribute("aria-describedby");
  });

  it("opens on keyboard focus and hides on blur", () => {
    const trigger = renderTooltip();

    act(() => trigger.focus());
    expect(trigger).toHaveFocus();
    expect(trigger).toHaveAccessibleDescription("Helpful hint");

    act(() => trigger.blur());
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  });

  it("hides on Escape", () => {
    const trigger = renderTooltip();

    act(() => trigger.focus());
    fireEvent.keyDown(trigger, { key: "Escape" });

    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  });

  it("stays hidden when disabled", () => {
    const trigger = renderTooltip({ disabled: true });

    fireEvent.mouseEnter(trigger);
    fireEvent.focus(trigger);

    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  });
});
