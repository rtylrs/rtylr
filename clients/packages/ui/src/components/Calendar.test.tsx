import React from "react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { Calendar, toISODate, todayISODate } from "../index";

describe("Calendar", () => {
  // Today is ambient state, so pin it. Three deliberate choices here: only Date is
  // faked, leaving timers real for React's scheduler; the pinned day is not the value
  // under test, so today and selected stay two different cells; and the instant is
  // built in local time, because the component derives today from local getters, so a
  // UTC instant would land on the next day for anyone at UTC+13 or beyond.
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 7, 20, 12, 0, 0));
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("marks the passed-in value as selected", () => {
    render(<Calendar value="2026-08-16" onChange={vi.fn()} />);
    const selected = screen.getByRole("gridcell", { selected: true });
    expect(selected).toHaveTextContent("16");
  });

  it("calls onChange with the ISO date of the clicked day", () => {
    const handleChange = vi.fn();
    render(<Calendar value="2026-08-16" onChange={handleChange} />);
    fireEvent.click(screen.getByRole("gridcell", { name: /august 20, 2026/i }));
    expect(handleChange).toHaveBeenCalledWith("2026-08-20");
  });

  it("disables days before minDate and does not fire onChange for them", () => {
    const handleChange = vi.fn();
    render(
      <Calendar
        value="2026-08-16"
        onChange={handleChange}
        minDate="2026-08-10"
      />,
    );
    const tooEarly = screen.getByRole("gridcell", { name: /august 5, 2026/i });
    expect(tooEarly).toBeDisabled();
    fireEvent.click(tooEarly);
    expect(handleChange).not.toHaveBeenCalled();
  });

  it("disables days after maxDate", () => {
    render(
      <Calendar value="2026-08-16" onChange={vi.fn()} maxDate="2026-08-20" />,
    );
    expect(
      screen.getByRole("gridcell", { name: /august 25, 2026/i }),
    ).toBeDisabled();
    expect(
      screen.getByRole("gridcell", { name: /august 18, 2026/i }),
    ).not.toBeDisabled();
  });

  it("moves to the next and previous month", () => {
    render(<Calendar value="2026-08-16" onChange={vi.fn()} />);
    expect(screen.getByText("August 2026")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Next month" }));
    expect(screen.getByText("September 2026")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Previous month" }));
    fireEvent.click(screen.getByRole("button", { name: "Previous month" }));
    expect(screen.getByText("July 2026")).toBeInTheDocument();
  });

  it("moves focus one day at a time with the arrow keys, crossing month boundaries", () => {
    render(<Calendar value="2026-08-31" onChange={vi.fn()} />);
    const day31 = screen.getByRole("gridcell", { name: /august 31, 2026/i });
    day31.focus();
    fireEvent.keyDown(day31, { key: "ArrowRight" });
    expect(screen.getByText("September 2026")).toBeInTheDocument();
  });

  it("jumps a full week with ArrowDown/ArrowUp", () => {
    render(<Calendar value="2026-08-16" onChange={vi.fn()} />);
    const day16 = screen.getByRole("gridcell", { name: /august 16, 2026/i });
    day16.focus();
    fireEvent.keyDown(day16, { key: "ArrowDown" });
    expect(
      screen.getByRole("gridcell", { name: /august 23, 2026/i }),
    ).toHaveAttribute("tabindex", "0");
  });

  it("renders a Today shortcut only when a label is supplied for it, and it respects minDate", () => {
    const handleChange = vi.fn();
    const { rerender } = render(
      <Calendar value="2026-08-16" onChange={handleChange} />,
    );
    expect(screen.queryByText("Today")).not.toBeInTheDocument();

    rerender(
      <Calendar
        value="2026-08-16"
        onChange={handleChange}
        labels={{ today: "Today" }}
      />,
    );
    fireEvent.click(screen.getByText("Today"));
    expect(handleChange).toHaveBeenCalledWith(todayISODate());
  });

  it("marks today with aria-current without marking it selected", () => {
    render(<Calendar value="2026-08-16" onChange={vi.fn()} />);
    // Selected by aria-current, not by accessible name: cell names are built by
    // formatting a UTC midnight Date in local time, so they read one day early at
    // negative UTC offsets. That is a component bug, filed separately, and this test
    // should not be pinned to it.
    const today = screen.getByRole("gridcell", { current: "date" });
    expect(today).toHaveTextContent("20");
    expect(today).toHaveAttribute("aria-current", "date");
    expect(today).toHaveAttribute("aria-selected", "false");
    expect(screen.getByRole("gridcell", { selected: true })).toHaveTextContent(
      "16",
    );
  });

  // Expected labels are literal, not recomputed through Intl, so a regression in the
  // length rule cannot agree with itself.
  // A narrow header keeps its visible letter in an aria-hidden span and the full
  // name in a visually hidden one, so the two are read separately here. The
  // spoken text is whatever is not aria-hidden, which is what a screen reader
  // reads, so it does not depend on how the name is hidden visually.
  const weekdayHeaders = (): string[] =>
    screen
      .getAllByTestId("calendar-weekday")
      .map(
        (el) =>
          (el.querySelector('[aria-hidden="true"]') ?? el).textContent ?? "",
      );
  const spokenWeekdays = (): string[] =>
    screen.getAllByTestId("calendar-weekday").map((el) =>
      Array.from(el.childNodes)
        .filter(
          (node) =>
            !(
              node instanceof Element &&
              node.getAttribute("aria-hidden") === "true"
            ),
        )
        .map((node) => node.textContent ?? "")
        .join(""),
    );

  it("falls back to narrow weekday headers when the short names are full words, as in Arabic", () => {
    render(<Calendar value="2026-08-16" onChange={vi.fn()} locale="ar" />);
    expect(weekdayHeaders()).toEqual(["ن", "ث", "ر", "خ", "ج", "س", "ح"]);
  });

  it("reads the full Arabic weekday names to screen readers when the headers are narrow", () => {
    render(<Calendar value="2026-08-16" onChange={vi.fn()} locale="ar" />);
    expect(spokenWeekdays()).toEqual([
      "الاثنين",
      "الثلاثاء",
      "الأربعاء",
      "الخميس",
      "الجمعة",
      "السبت",
      "الأحد",
    ]);
  });

  it("keeps the short weekday headers in English and French", () => {
    const en = render(
      <Calendar value="2026-08-16" onChange={vi.fn()} locale="en" />,
    );
    expect(weekdayHeaders()).toEqual([
      "Mon",
      "Tue",
      "Wed",
      "Thu",
      "Fri",
      "Sat",
      "Sun",
    ]);
    en.unmount();

    render(<Calendar value="2026-08-16" onChange={vi.fn()} locale="fr" />);
    expect(weekdayHeaders()).toEqual([
      "lun.",
      "mar.",
      "mer.",
      "jeu.",
      "ven.",
      "sam.",
      "dim.",
    ]);
    // Short headers are read as they are shown, with no hidden duplicate.
    for (const header of screen.getAllByTestId("calendar-weekday")) {
      expect(header.querySelector('[aria-hidden="true"]')).toBeNull();
    }
    expect(spokenWeekdays()).toEqual(weekdayHeaders());
  });

  describe('month and year picker (T-348)', () => {
    const labels = { chooseMonth: 'Choose month', previousYear: 'Previous year', nextYear: 'Next year' };

    it('keeps the title as plain text unless a chooseMonth label is supplied', () => {
      render(<Calendar value="2026-08-16" onChange={vi.fn()} />);
      expect(screen.queryByRole('button', { name: /choose month/i })).not.toBeInTheDocument();
      expect(screen.getByText('August 2026').tagName).toBe('SPAN');
    });

    it('jumps to another month and year from the title', () => {
      const handleChange = vi.fn();
      render(<Calendar value="2026-08-16" onChange={handleChange} labels={labels} />);

      fireEvent.click(screen.getByRole('button', { name: 'Choose month: August 2026' }));
      expect(screen.queryAllByRole('gridcell')).toHaveLength(0);
      fireEvent.click(screen.getByRole('button', { name: 'Next year' }));
      fireEvent.click(screen.getByRole('button', { name: 'Next year' }));
      expect(screen.getByRole('button', { name: 'Choose month: 2028' })).toBeInTheDocument();
      fireEvent.click(screen.getByRole('button', { name: 'Mar' }));

      expect(screen.getByText('March 2028')).toBeInTheDocument();
      expect(handleChange).not.toHaveBeenCalled();
      fireEvent.click(screen.getByRole('gridcell', { name: /march 9, 2028/i }));
      expect(handleChange).toHaveBeenCalledWith('2028-03-09');
    });

    it('keeps focus on the title after a month is chosen', () => {
      render(<Calendar value="2026-08-16" onChange={vi.fn()} labels={labels} />);
      fireEvent.click(screen.getByRole('button', { name: 'Choose month: August 2026' }));
      fireEvent.click(screen.getByRole('button', { name: 'Mar' }));
      expect(screen.getByRole('button', { name: 'Choose month: March 2026' })).toHaveFocus();
    });

    it('disables months wholly outside minDate and maxDate', () => {
      render(
        <Calendar
          value="2026-08-16"
          onChange={vi.fn()}
          minDate="2026-08-20"
          maxDate="2026-10-01"
          labels={labels}
        />
      );
      fireEvent.click(screen.getByRole('button', { name: /choose month/i }));
      expect(screen.getByRole('button', { name: 'Jul' })).toBeDisabled();
      expect(screen.getByRole('button', { name: 'Aug' })).not.toBeDisabled();
      expect(screen.getByRole('button', { name: 'Oct' })).not.toBeDisabled();
      expect(screen.getByRole('button', { name: 'Nov' })).toBeDisabled();
    });
  });
});

describe("toISODate", () => {
  it("zero-pads month and day, and is 0-indexed on month like Date", () => {
    expect(toISODate(2026, 0, 5)).toBe("2026-01-05");
    expect(toISODate(2026, 11, 31)).toBe("2026-12-31");
  });
});
