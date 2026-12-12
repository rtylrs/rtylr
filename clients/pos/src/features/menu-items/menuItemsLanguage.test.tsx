/**
 * The catalogue screen in Arabic: the title, the counted subtitle and the
 * hidden-item badge are translated.
 */
import React from "react";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { switchLanguage } from "../../test/i18n";
import MenuItemsScreen from "./index";

vi.mock("@voxire/api", () => ({
  createOneKitClient: () => ({
    listBranchMenuItems: vi.fn(async () => ({
      items: [{ menuItemId: "2", isVisible: false }],
    })),
    upsertBranchMenuItem: vi.fn(),
  }),
}));

vi.mock("sonner", () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

vi.mock("./useMenuItems", () => ({
  useMenuItems: () => ({
    items: [
      { id: "1", name: "Latte", salePrice: 4, category: "Drinks" },
      { id: "2", name: "Mocha", salePrice: 5, category: "Drinks" },
    ],
    categories: ["Drinks"],
    loading: false,
    error: null,
    reload: vi.fn(),
  }),
}));

vi.mock("../../shared/components/ItemTile", () => ({
  default: ({ item }: { item: { name: string } }) => <div>{item.name}</div>,
}));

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

vi.mock("../../shared/stores/cartStore", () => ({
  useCartStore: (selector: (s: { addItem: () => void }) => unknown) =>
    selector({ addItem: vi.fn() }),
}));

vi.mock("../../shared/stores/settingsStore", () => ({
  useSettingsStore: (selector: (s: { businessProfile: string }) => unknown) =>
    selector({ businessProfile: "restaurant" }),
}));

vi.mock("../../shared/stores/terminalContextStore", () => ({
  useTerminalContextStore: (selector: (s: { locationId: number }) => unknown) =>
    selector({ locationId: 4 }),
}));

describe("menu items screen in Arabic", () => {
  afterEach(() => cleanup());

  it("translates the title, the item count and the hidden badge", async () => {
    await switchLanguage("ar");
    render(<MenuItemsScreen />);

    expect(screen.getByRole("heading", { name: "أصناف القائمة" })).toBeTruthy();
    expect(screen.getByText("صنفان")).toBeTruthy();
    expect(screen.getByPlaceholderText("ابحث في القائمة…")).toBeTruthy();
    expect(await screen.findByText("موقوف")).toBeTruthy();
  });
});
