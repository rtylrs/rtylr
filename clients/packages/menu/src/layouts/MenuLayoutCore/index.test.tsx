import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import MenuLayoutCore from "./index";
import type { MenuCategoryData } from "../../components/MenuCategory";
import { DEFAULT_LAYOUT_CONFIG, type MenuLayoutConfig } from "../../types";

const categories: MenuCategoryData[] = [
  {
    id: "coffee",
    name: "Coffee",
    items: [{ id: "1", name: "Espresso", price: 3 }],
  },
];

const config: Partial<MenuLayoutConfig> = {
  pages: { gallery: true },
};

describe("MenuLayoutCore", () => {
  it("switches About content per field and sends the displayed address to Maps", () => {
    vi.spyOn(window, "scrollTo").mockImplementation(() => undefined);
    const props = {
      business: { name: "Cafe", address: "Main Street" },
      categories,
      config: {
        pages: { menu: true, about: true },
        content: {
          about: {
            story: "Our cafe",
            hours: "Every day",
            translations: { ar: { story: "مقهانا", hours: "  ", address: "شارع المرفأ" } },
          },
        },
      },
    };
    const view = render(<MenuLayoutCore {...props} activeLocale="ar-LB" />);
    fireEvent.click(screen.getByRole("button", { name: "من نحن" }));
    expect(screen.getByText("مقهانا")).toBeTruthy();
    expect(screen.getAllByText(/Every day/).length).toBeGreaterThan(0);
    expect(screen.getByRole("link", { name: /شارع المرفأ/ }).getAttribute("href")).toBe(
      `https://maps.google.com/?q=${encodeURIComponent("شارع المرفأ")}`,
    );
    view.rerender(<MenuLayoutCore {...props} activeLocale="en" />);
    expect(screen.getByText("Our cafe")).toBeTruthy();
    expect(screen.queryByText("مقهانا")).toBeNull();
    expect(screen.getByRole("link", { name: /Main Street/ })).toBeTruthy();
  });

  it("falls back to the menu when the active page is disabled by a config update", () => {
    vi.spyOn(window, "scrollTo").mockImplementation(() => undefined);
    const view = render(
      <MenuLayoutCore
        business={{ name: "Cafe" }}
        categories={categories}
        config={config}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Gallery" }));
    expect(screen.getByText("No photos yet.")).toBeTruthy();

    view.rerender(
      <MenuLayoutCore
        business={{ name: "Cafe" }}
        categories={categories}
        config={{ pages: { gallery: false } }}
      />,
    );

    expect(screen.getByRole("heading", { name: "Coffee" })).toBeTruthy();
    expect(screen.queryByText("No photos yet.")).toBeNull();
  });

  it("applies custom colors, scoped CSS, RTL direction, and keeps Powered by RTYLR visible", () => {
    const { container } = render(
      <MenuLayoutCore
        business={{ name: "Maison Cafe" }}
        categories={categories}
        activeLocale="ar"
        config={{
          colors: { primary: "#111827", accent: "#c8a96e", bg: "#101014" },
          customCss: ".rtylr-menu-root { letter-spacing: 0.02em; }",
        }}
      />,
    );

    const root = container.querySelector(".rtylr-menu-root") as HTMLElement;
    expect(root.getAttribute("dir")).toBe("rtl");
    expect(root.style.getPropertyValue("--menu-accent")).toBe("#c8a96e");
    expect(root.style.getPropertyValue("--menu-bg")).toBe("#101014");
    expect(screen.getByTestId("menu-custom-css").textContent).toContain("letter-spacing");
    expect(screen.getByText("Powered by RTYLR")).toBeTruthy();
  });

  it("switches currencies dynamically and triggers table actions", async () => {
    const onTableAction = vi.fn().mockResolvedValue(undefined);
    render(
      <MenuLayoutCore
        business={{ name: "Bistro" }}
        categories={categories}
        tableLabel="Table 4"
        onTableAction={onTableAction}
        banners={[{ id: "b1", title: "Happy Hour 20% Off" }]}
        stampCards={[
          { id: "s1", title: "Coffee Club", stampsRequired: 5, rewardLabel: "Free Espresso" },
        ]}
        currencies={[
          { code: "USD", symbol: "$", exchangeRate: 1, decimalPlaces: 2, isDefault: true },
          { code: "EUR", symbol: "€", exchangeRate: 0.9, decimalPlaces: 2 },
        ]}
      />,
    );

    expect(screen.getByText("Happy Hour 20% Off")).toBeTruthy();
    expect(screen.getByText(/Coffee Club/)).toBeTruthy();
    expect(screen.getByText("$3.00")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Language and currency" }));
    fireEvent.click(screen.getByRole("button", { name: "EUR (€)" }));
    expect(screen.getByText("€2.70")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Table service" }));
    fireEvent.click(screen.getByRole("button", { name: /Call Staff/ }));
    await waitFor(() => expect(onTableAction).toHaveBeenCalledWith("call_waiter"));
    expect(await screen.findByText(/Staff notified/)).toBeTruthy();
  });

  it("surfaces table action errors and closes sheets on Escape", async () => {
    const onTableAction = vi.fn().mockRejectedValue(new Error("network"));
    render(
      <MenuLayoutCore
        business={{ name: "Bistro" }}
        categories={categories}
        tableLabel="Table 4"
        onTableAction={onTableAction}
        stampCards={[
          { id: "s1", title: "Coffee Club", stampsRequired: 5, rewardLabel: "Free Espresso" },
        ]}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Table service" }));
    expect(screen.getByRole("dialog")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Call Staff/ }));
    expect(await screen.findByText(/Could not send request/)).toBeTruthy();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("hides table pill when dine-in is off, avoids nested main in previewMode, and shows preview checkout notice", async () => {
    const { container } = render(
      <MenuLayoutCore
        business={{ name: "Bistro" }}
        categories={categories}
        tableLabel="Table 4"
        previewMode
        config={{
          features: {
            enableOrdering: true,
            fulfillmentModes: { dineIn: false, selfService: true, pickup: true, delivery: false },
          },
        }}
      />,
    );

    expect(screen.queryByText("Table 4")).toBeNull();
    expect(container.querySelector("main")).toBeNull();

    // Add item and open cart -> Place Order shows preview-only notice instead of silently closing.
    fireEvent.click(screen.getByRole("button", { name: /Add Espresso/i }));
    fireEvent.click(screen.getByRole("button", { name: /View Order/i }));
    fireEvent.click(screen.getByRole("button", { name: /Place Order/i }));
    expect(await screen.findByText(/Preview only/)).toBeTruthy();
  });

  it("validates and submits consenting guest details to CRM capture callback", async () => {
    const onCaptureCrmGuest = vi.fn().mockResolvedValue(undefined);
    render(
      <MenuLayoutCore
        business={{ name: "Bistro" }}
        categories={categories}
        onCaptureCrmGuest={onCaptureCrmGuest}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Stay in touch" }));
    // Nobody is signed up for offers by default.
    const consent = screen.getByRole("checkbox") as HTMLInputElement;
    expect(consent.checked).toBe(false);
    expect((screen.getByRole("button", { name: "Save my details" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(consent);
    // Empty submission shows validation alert and does not submit.
    fireEvent.click(screen.getByRole("button", { name: "Save my details" }));
    expect(screen.getByRole("alert").textContent).toContain("phone number or email");
    expect(onCaptureCrmGuest).not.toHaveBeenCalled();

    fireEvent.change(screen.getByLabelText("Full name"), { target: { value: "Nadia" } });
    fireEvent.change(screen.getByLabelText("Phone number"), { target: { value: "+15550002222" } });
    fireEvent.click(screen.getByRole("button", { name: "Save my details" }));

    await waitFor(() =>
      expect(onCaptureCrmGuest).toHaveBeenCalledWith({
        name: "Nadia",
        phone: "+15550002222",
        email: undefined,
        consent: true,
      }),
    );
    expect(await screen.findByText(/Your details have been saved/)).toBeTruthy();
  });

  it("starts empty for the next guest on the same device", async () => {
    const onCaptureCrmGuest = vi.fn().mockResolvedValue(undefined);
    render(
      <MenuLayoutCore
        business={{ name: "Bistro" }}
        categories={categories}
        onCaptureCrmGuest={onCaptureCrmGuest}
      />,
    );
    const fillIn = () => {
      fireEvent.click(screen.getByRole("button", { name: "Stay in touch" }));
      expect((screen.getByRole("checkbox") as HTMLInputElement).checked).toBe(false);
      expect((screen.getByLabelText("Phone number") as HTMLInputElement).value).toBe("");
      fireEvent.click(screen.getByRole("checkbox"));
      fireEvent.change(screen.getByLabelText("Phone number"), { target: { value: "+15550002222" } });
    };

    // One guest signs up, the next one closes the form halfway.
    fillIn();
    fireEvent.click(screen.getByRole("button", { name: "Save my details" }));
    await screen.findByText(/Your details have been saved/);
    fillIn();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("checkbox")).toBeNull());
    fillIn();
    expect(onCaptureCrmGuest).toHaveBeenCalledTimes(1);
  });

  it("scrolls to the top of a clicked category section below the sticky header", () => {
    const scrollToSpy = vi.fn();
    const multiCategories: MenuCategoryData[] = [
      { id: "coffee", name: "Coffee", items: [{ id: "1", name: "Espresso", price: 3 }] },
      { id: "pastries", name: "Pastries", items: [{ id: "2", name: "Croissant", price: 4 }] },
    ];

    const { container } = render(
      <div data-testid="scroll-wrapper" style={{ overflowY: "auto", height: "600px" }}>
        <MenuLayoutCore
          business={{ name: "Cafe" }}
          categories={multiCategories}
          config={{ header: { ...DEFAULT_LAYOUT_CONFIG.header, sticky: true } }}
        />
      </div>,
    );

    const wrapper = screen.getByTestId("scroll-wrapper");
    Object.defineProperty(wrapper, "scrollHeight", { value: 2000, configurable: true });
    Object.defineProperty(wrapper, "clientHeight", { value: 600, configurable: true });
    Object.defineProperty(wrapper, "scrollTop", { value: 100, writable: true, configurable: true });
    wrapper.scrollTo = scrollToSpy;
    wrapper.getBoundingClientRect = () =>
      ({ top: 0, bottom: 600, left: 0, right: 400, width: 400, height: 600, x: 0, y: 0, toJSON: () => ({}) });

    const header = container.querySelector("header") as HTMLElement;
    header.getBoundingClientRect = () =>
      ({ top: 0, bottom: 120, left: 0, right: 400, width: 400, height: 120, x: 0, y: 0, toJSON: () => ({}) });

    const pastriesSection = container.querySelector("#category-pastries") as HTMLElement;
    pastriesSection.getBoundingClientRect = () =>
      ({ top: 500, bottom: 900, left: 0, right: 400, width: 400, height: 400, x: 0, y: 500, toJSON: () => ({}) });

    fireEvent.click(screen.getByRole("button", { name: "Pastries" }));

    // scrollTop(100) + (sectionTop(500) - containerTop(0)) - (headerHeight(120) + 12px padding) = 468
    expect(scrollToSpy).toHaveBeenCalledWith({ top: 468, behavior: "smooth" });

    // Clicking back to the first category returns cleanly to the very top of the menu.
    fireEvent.click(screen.getByRole("button", { name: "Coffee" }));
    expect(scrollToSpy).toHaveBeenLastCalledWith({ top: 0, behavior: "smooth" });
  });

  it("renders configured About, Gallery, Offers, and submits Reviews via callback", async () => {
    vi.spyOn(window, "scrollTo").mockImplementation(() => undefined);
    const onSubmitReview = vi.fn().mockResolvedValue(undefined);
    render(
      <MenuLayoutCore
        business={{
          name: "Voxire Cafe",
          address: "123 Cedar St",
          reviews: [
            { id: "r1", author: "Lina", rating: 5, comment: "Loved the matcha", date: "2026-11-27" },
          ],
        }}
        categories={categories}
        banners={[{ id: "b1", title: "Morning Combo", body: "Coffee + Croissant $8" }]}
        onSubmitReview={onSubmitReview}
        config={{
          pages: { menu: true, about: true, gallery: true, offers: true, reviews: true },
          content: {
            about: {
              story: "Roasted fresh every morning.",
              hours: "Daily 8am - 10pm",
              socials: { instagram: "@voxirecafe" },
            },
            gallery: ["https://cdn.example.com/cafe-1.jpg"],
            offers: [
              { id: "o1", title: "Happy Hour", description: "20% off iced drinks", badge: "20% OFF" },
            ],
            includeBannersInOffers: true,
          },
        }}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "About" }));
    expect(screen.getByText("Roasted fresh every morning.")).toBeTruthy();
    expect(screen.getByText("123 Cedar St")).toBeTruthy();
    expect(screen.getByText("Daily 8am - 10pm")).toBeTruthy();
    expect(screen.getByText("Instagram · @voxirecafe")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Gallery" }));
    expect(screen.getByRole("button", { name: "View photo 1" })).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Offers" }));
    expect(screen.getByText("Happy Hour")).toBeTruthy();
    expect(screen.getByText("Morning Combo")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Reviews" }));
    expect(screen.getByText("Loved the matcha")).toBeTruthy();
    fireEvent.click(screen.getAllByText("★")[9]); // 5th interactive star
    fireEvent.change(screen.getByPlaceholderText("Your name"), { target: { value: "Karim" } });
    fireEvent.change(screen.getByPlaceholderText("Tell us about your experience…"), {
      target: { value: "Great atmosphere!" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Submit Review" }));

    await waitFor(() =>
      expect(onSubmitReview).toHaveBeenCalledWith({
        authorName: "Karim",
        rating: 5,
        comment: "Great atmosphere!",
      }),
    );
    expect(await screen.findByText(/once approved by the restaurant/i)).toBeTruthy();
  });
});
