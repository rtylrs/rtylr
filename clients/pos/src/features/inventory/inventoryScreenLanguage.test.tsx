/**
 * The inventory screen in Arabic: fixed labels and the fallback unit are
 * copy, and a validation error the stock workflow throws is shown translated.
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
import InventoryScreen from "./index";

const stock = vi.hoisted(() => ({
  listBranchInventory: vi.fn(),
  listLowStock: vi.fn(),
  recordStockAction: vi.fn(),
}));
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));

vi.mock("./stockActionClient", () => stock);

vi.mock("@voxire/api", () => ({
  createOneKitClient: () => ({
    getMyLocations: vi.fn(async () => ({ locations: [] })),
    listLocations: vi.fn(async () => ({ locations: [] })),
  }),
}));

vi.mock("@tanstack/react-query", () => ({
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}));

vi.mock("sonner", () => ({ toast: toastMock }));

vi.mock("../../layouts/ScreenLayout", () => ({
  default: ({
    title,
    subtitle,
    children,
  }: {
    title: string;
    subtitle?: string;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      <p>{subtitle}</p>
      {children}
    </div>
  ),
}));

vi.mock("../../shared/stores/terminalContextStore", () => ({
  useTerminalContextStore: (selector: (s: { locationId: number }) => unknown) =>
    selector({ locationId: 4 }),
}));

vi.mock("../../shared/stores/employeeSessionStore", () => ({
  useEmployeeSessionStore: (
    selector: (s: { employee: { id: number } }) => unknown,
  ) => selector({ employee: { id: 9 } }),
}));

describe("inventory screen in Arabic", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    stock.listBranchInventory.mockResolvedValue({
      inventory: [
        { itemId: "1", name: "Flour", currentQty: 2 },
        { itemId: "2", name: "Sugar", currentQty: 30, unit: "kg" },
      ],
    });
    stock.listLowStock.mockResolvedValue({
      items: [{ itemId: "1", name: "Flour", currentQty: 2 }],
    });
  });

  afterEach(() => cleanup());

  it("translates the labels and keeps the catalogue unit as data", async () => {
    await switchLanguage("ar");
    render(<InventoryScreen />);

    expect(screen.getByRole("heading", { name: "المخزون" })).toBeTruthy();
    expect(screen.getByText("الفرع ⁨4⁩")).toBeTruthy();
    expect(await screen.findByText("صنف واحد منخفض المخزون")).toBeTruthy();
    expect(screen.getByText("وحدة")).toBeTruthy();
    expect(screen.getByText("kg")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "استلام" })).toHaveLength(2);
  });

  it("joins the low stock names with the Arabic comma", async () => {
    const names = ["Flour", "Sugar", "Salt", "Yeast", "Oil", "Rice"];
    stock.listLowStock.mockResolvedValue({
      items: names.map((name, index) => ({
        itemId: String(index + 1),
        name,
        currentQty: 1,
      })),
    });
    await switchLanguage("ar");
    render(<InventoryScreen />);

    expect(
      await screen.findByText("Flour، Sugar، Salt، Yeast، وصنفان آخران"),
    ).toBeTruthy();
  });

  it("shows a workflow validation error in Arabic", async () => {
    await switchLanguage("ar");
    render(<InventoryScreen />);

    fireEvent.click(
      (await screen.findAllByRole("button", { name: "استلام" }))[0],
    );
    fireEvent.change(screen.getByPlaceholderText("0"), {
      target: { value: "0" },
    });
    fireEvent.change(screen.getByPlaceholderText("مثال: توريد أسبوعي"), {
      target: { value: "x" },
    });
    const buttons = screen.getAllByRole("button", { name: "استلام" });
    fireEvent.click(buttons[buttons.length - 1]);

    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith(
        "يجب أن تكون الكمية أكبر من صفر.",
      ),
    );
    expect(stock.recordStockAction).not.toHaveBeenCalled();
  });
});
