import React, { useState } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { switchLanguage } from "../../test/i18n";
import type { UseReasonListResult } from "../services/reasons/useReasonList";
import { NO_CHOICE, type ReasonChoice } from "../services/reasons/reasonChoice";

const answer = vi.hoisted(() => ({
  current: {
    list: undefined,
    loading: false,
    failed: false,
  } as UseReasonListResult,
}));

vi.mock("../services/reasons/useReasonList", () => ({
  useReasonList: () => answer.current,
}));

import ReasonPicker from "./ReasonPicker";

const seen: ReasonChoice[] = [];

function Harness(): React.ReactElement {
  const [choice, setChoice] = useState<ReasonChoice>(NO_CHOICE);
  return (
    <ReasonPicker
      kind="void"
      value={choice}
      onChange={(next) => {
        seen.push(next);
        setChoice(next);
      }}
    />
  );
}

afterEach(() => {
  cleanup();
  seen.length = 0;
  answer.current = { list: undefined, loading: false, failed: false };
});

describe("reason picker", () => {
  it("offers the owner's list in the cashier's language, with Other last", async () => {
    answer.current = {
      list: {
        kind: "void",
        version: 2,
        reasons: [{ code: "customer_left" }, { label: "Spilled drink" }],
      },
      loading: false,
      failed: false,
    };
    await switchLanguage("ar");
    render(<Harness />);
    expect(
      screen
        .getAllByRole("radio")
        .map((radio) => radio.closest("label")?.textContent),
    ).toEqual(["غادر العميل", "Spilled drink", "أخرى"]);
    expect(screen.getByLabelText("ملاحظة (اختيارية)")).toBeTruthy();
  });

  it("makes the note required once Other is picked", () => {
    answer.current = {
      list: { reasons: [{ code: "customer_left" }] },
      loading: false,
      failed: false,
    };
    render(<Harness />);
    fireEvent.click(screen.getByRole("radio", { name: "Other" }));
    const note = screen.getByLabelText("Note (required)");
    expect(note.getAttribute("aria-required")).toBe("true");
    expect(
      screen.getByText("Other needs a note that says what happened."),
    ).toBeTruthy();
    fireEvent.change(note, { target: { value: "burnt toast" } });
    expect(seen[seen.length - 1]).toEqual({
      reason: "other",
      note: "burnt toast",
    });
  });

  it("offers Other alone and says why when the list cannot be read", () => {
    answer.current = { list: undefined, loading: false, failed: true };
    render(<Harness />);
    expect(screen.getAllByRole("radio")).toHaveLength(1);
    expect(screen.getByRole("alert").textContent).toBe(
      "The reasons could not be loaded. Pick Other and say what happened in the note.",
    );
  });

  it("keeps a list read earlier when a later read fails", () => {
    answer.current = {
      list: { reasons: [{ code: "customer_left" }] },
      loading: false,
      failed: true,
    };
    render(<Harness />);
    expect(screen.getAllByRole("radio")).toHaveLength(2);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("offers Other while the list loads and keeps the pick once it arrives", () => {
    answer.current = { list: undefined, loading: true, failed: false };
    const { rerender } = render(<Harness />);
    expect(screen.getByRole("status").textContent).toBe("Loading reasons");
    expect(screen.getAllByRole("radio")).toHaveLength(1);
    fireEvent.click(screen.getByRole("radio", { name: "Other" }));

    answer.current = {
      list: { reasons: [{ code: "customer_left" }] },
      loading: false,
      failed: false,
    };
    rerender(<Harness />);
    expect(screen.queryByRole("status")).toBeNull();
    expect(screen.getAllByRole("radio")).toHaveLength(2);
    expect(
      screen.getByRole<HTMLInputElement>("radio", { name: "Other" }).checked,
    ).toBe(true);
  });
});
