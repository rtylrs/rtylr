import React from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";

const updatePOSSettings = vi.hoisted(() => vi.fn());
const toastMock = vi.hoisted(() => ({
  error: vi.fn(),
  success: vi.fn(),
  info: vi.fn(),
}));

vi.mock("@voxire/api", () => ({
  createOneKitClient: () => ({ updatePOSSettings }),
}));

const signedIn = { "X-POS-Operator-Token": "maya.pin.token" };
vi.mock("../../shared/services/api/operatorToken", () => ({
  operatorTokenHeader: () => signedIn,
}));

vi.mock("sonner", () => ({ toast: toastMock }));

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

vi.mock("../../shared/utils/platform", () => ({
  isTauri: () => true,
  canUseNativeHardware: () => true,
}));

vi.mock("../../shared/services/hardware/hardwareDiscovery", () => ({
  listPrinters: () =>
    Promise.resolve([
      { name: "EPSON TM-T88VI", isDefault: true, connectionType: "USB" },
    ]),
  listSerialPorts: () =>
    Promise.resolve([
      {
        portName: "COM3",
        manufacturer: null,
        product: null,
        vid: null,
        pid: null,
      },
      {
        portName: "COM4",
        manufacturer: null,
        product: null,
        vid: null,
        pid: null,
      },
    ]),
}));

import SettingsScreen from "./index";
import { useSettingsStore } from "../../shared/stores/settingsStore";
import { useUserStore } from "../../shared/stores/userStore";
import { switchLanguage } from "../../test/i18n";

describe("SettingsScreen", () => {
  beforeEach(() => {
    useSettingsStore.getState().reset();
    updatePOSSettings.mockReset();
    updatePOSSettings.mockResolvedValue({ settings: undefined });
    toastMock.success.mockReset();
  });

  afterEach(cleanup);

  it("keeps the English save label the e2e suite clicks", async () => {
    render(<SettingsScreen />);

    expect(
      screen.getByRole("button", { name: "Save Business Settings" }),
    ).toBeTruthy();
    expect(
      await screen.findByText("1 printer · 2 serial ports detected"),
    ).toBeTruthy();
  });

  it("offers no tip control and keeps what was saved for tips", async () => {
    useSettingsStore.getState().setFeature("tips", true);
    useSettingsStore.getState().setTipPresets([0.05, 0.1, 0.15, 0.2]);
    render(<SettingsScreen />);

    expect(screen.queryByText("Tips")).toBeNull();
    expect(screen.queryByText("Tip Presets")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Save Business Settings" }));

    await waitFor(() => expect(updatePOSSettings).toHaveBeenCalledOnce());
    expect(updatePOSSettings.mock.calls[0][0].features.tips).toBe(true);
    expect(useSettingsStore.getState().tipPresets).toEqual([0.05, 0.1, 0.15, 0.2]);
  });

  it("hints at the workspace name while the till has none of its own", () => {
    useUserStore.setState({ businessId: "7", businessProfile: { id: "7", accountName: "Voxire" } });
    render(<SettingsScreen />);

    const name = screen.getByPlaceholderText("Voxire") as HTMLInputElement;
    expect(name.value).toBe("");
    fireEvent.change(name, { target: { value: "Voxire Cafe" } });
    expect(useSettingsStore.getState().business.name).toBe("Voxire Cafe");
  });

  it("renders in Arabic and still saves the untranslated profile id", async () => {
    await switchLanguage("ar");
    render(<SettingsScreen />);

    expect(
      screen.getByRole("heading", { level: 1, name: "الإعدادات" }),
    ).toBeTruthy();
    const retail = screen.getByRole("option", {
      name: "بيع بالتجزئة",
    }) as HTMLOptionElement;
    expect(retail.value).toBe("retail");
    expect(
      await screen.findByRole("option", {
        name: /EPSON TM-T88VI.*\(افتراضية، .*USB/,
      }),
    ).toBeTruthy();

    fireEvent.click(
      screen.getByRole("button", { name: "حفظ إعدادات النشاط التجاري" }),
    );

    await waitFor(() =>
      expect(toastMock.success).toHaveBeenCalledWith(
        "تم حفظ إعدادات نقطة البيع",
      ),
    );
    expect(updatePOSSettings).toHaveBeenCalledWith(
      expect.objectContaining({ businessProfile: "retail" }),
      { headers: signedIn },
    );
  });
});
