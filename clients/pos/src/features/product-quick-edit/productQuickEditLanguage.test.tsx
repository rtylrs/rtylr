/**
 * Product quick edit in Arabic: the table headings and the validation error
 * raised before saving are shown in the cashier's language.
 */
import React from "react";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { switchLanguage } from "../../test/i18n";
import ProductQuickEditScreen from "./index";

const updateMenuItem = vi.hoisted(() => vi.fn(async () => ({})));
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
// One array for every render, as react-query returns: a fresh array each
// render would re-run the screen's draft effect forever.
const items = vi.hoisted(() => [
  { id: "5", name: "Latte", salePrice: 4, stock: 3 },
]);

vi.mock("@voxire/api", () => ({
  createOneKitClient: () => ({ updateMenuItem }),
}));

vi.mock("sonner", () => ({ toast: toastMock }));

vi.mock("../menu-items/useMenuItems", () => ({
  useMenuItems: () => ({
    items,
    categories: [],
    loading: false,
    error: null,
    reload: vi.fn(),
  }),
}));

vi.mock("../../layouts/ScreenLayout", () => ({
  default: ({
    title,
    children,
  }: {
    title: string;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      {children}
    </div>
  ),
}));

describe("product quick edit in Arabic", () => {
  beforeEach(() => vi.clearAllMocks());
  afterEach(() => cleanup());

  it("translates the headings and the missing stock error", async () => {
    await switchLanguage("ar");
    render(<ProductQuickEditScreen />);

    expect(
      screen.getByRole("heading", { name: "تعديل سريع للمنتجات" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("columnheader", { name: "السعر الجديد" }),
    ).toBeTruthy();

    fireEvent.change(screen.getAllByRole("spinbutton")[1]!, {
      target: { value: "" },
    });
    fireEvent.click(screen.getByRole("button", { name: "حفظ" }));

    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith(
        "أدخل كمية مخزون صالحة قبل الحفظ.",
      ),
    );
    expect(updateMenuItem).not.toHaveBeenCalled();
  });
});
