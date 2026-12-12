import React from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";

vi.mock("../../shared/services/hardware/hardwareHealth", () => ({
  checkHardwareHealth: () =>
    Promise.resolve({
      printer: { name: "printer", status: "ok", message: "COM3 responded" },
      drawer: { name: "drawer", status: "unreachable", message: "No answer" },
      kds: { name: "kds", status: "not_configured", message: "Not set" },
    }),
}));

import { HardwareHealthCheck } from "./HardwareHealthCheck";
import { useSettingsStore } from "../../shared/stores/settingsStore";
import { switchLanguage } from "../../test/i18n";

describe("HardwareHealthCheck", () => {
  afterEach(cleanup);

  it("labels devices and statuses in Arabic and shows device messages as sent", async () => {
    await switchLanguage("ar");
    const { printer, kdsHardware } = useSettingsStore.getState();
    render(<HardwareHealthCheck printer={printer} kds={kdsHardware} />);

    fireEvent.click(screen.getByRole("button", { name: "اختبار الاتصالات" }));

    expect(await screen.findByText("الطابعة")).toBeTruthy();
    expect(screen.getByText("الدرج")).toBeTruthy();
    expect(screen.getByText("شاشة المطبخ")).toBeTruthy();
    expect(screen.getByText("سليم")).toBeTruthy();
    expect(screen.getByText("تعذّر الوصول")).toBeTruthy();
    expect(screen.getByText("غير مُعدّ")).toBeTruthy();
    expect(screen.getByText("COM3 responded")).toBeTruthy();
  });
});
