/**
 * The staff screen in Arabic: role names are labels (the role id sent to the
 * API is unchanged), and the PIN length error a workflow throws is shown in
 * the cashier's language with the accepted range filled in.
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
import StaffScreen from "./index";

const listPOSUsers = vi.hoisted(() => vi.fn());
const updatePOSUser = vi.hoisted(() => vi.fn(async () => undefined));
const toastMock = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));

vi.mock("@voxire/api", () => ({
  createOneKitClient: () => ({
    listPOSUsers,
    updatePOSUser,
    deactivatePOSUser: vi.fn(),
  }),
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

vi.mock("../../shared/hooks/useCapabilities", () => ({
  useCapabilities: () => ({ role: "manager" }),
}));

vi.mock("../../shared/stores/terminalContextStore", () => ({
  useTerminalContextStore: () => ({ locationId: 3 }),
}));

describe("staff screen in Arabic", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    listPOSUsers.mockResolvedValue({
      users: [
        {
          id: 7,
          name: "Amira",
          role: "cashier",
          isActive: true,
          maxDiscountPct: 10,
          canVoid: false,
          canRefund: false,
          canApplyDiscount: false,
          canOpenDrawer: false,
        },
      ],
    });
  });

  afterEach(() => cleanup());

  it("labels the role and the editor in Arabic and keeps the role id as the value", async () => {
    await switchLanguage("ar");
    render(<StaffScreen />);

    expect(screen.getByRole("heading", { name: "الموظفون" })).toBeTruthy();
    expect(await screen.findByText("أمين صندوق")).toBeTruthy();

    fireEvent.click(screen.getByText("Amira"));
    const option = await screen.findByRole("option", { name: "أمين صندوق" });
    expect((option as HTMLOptionElement).value).toBe("cashier");
    expect(screen.getByText("إبطال الطلبات")).toBeTruthy();
    expect(
      screen.getByPlaceholderText("اتركه فارغًا للإبقاء على الرمز الحالي"),
    ).toBeTruthy();
  });

  it("shows the PIN length error in Arabic with the range filled in", async () => {
    await switchLanguage("ar");
    render(<StaffScreen />);
    fireEvent.click(await screen.findByText("Amira"));

    const input = screen.getByPlaceholderText(
      "اتركه فارغًا للإبقاء على الرمز الحالي",
    );
    fireEvent.change(input, { target: { value: "٤٥٦" } });
    fireEvent.click(screen.getByRole("button", { name: "حفظ" }));

    await waitFor(() =>
      expect(toastMock.error).toHaveBeenCalledWith(
        "يجب أن يكون عدد أرقام رمز PIN بين ⁨6⁩ و⁨12⁩.",
      ),
    );
    expect(updatePOSUser).not.toHaveBeenCalled();
  });

  it("explains a limit of 0 and warns when discounts are on without a limit", async () => {
    await switchLanguage("ar");
    render(<StaffScreen />);
    fireEvent.click(await screen.findByText("Amira"));

    expect(screen.getByText("القيمة 0 تعني عدم السماح بأي خصم.")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.click(screen.getByText("تطبيق الخصومات"));
    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.change(screen.getByLabelText("الحد الأقصى للخصم (٪)"), {
      target: { value: "" },
    });
    expect(screen.getByRole("alert").textContent).toBe(
      "الخصومات مفعّلة لكن الحدّ 0، لذا لا يمكن لهذا الموظف تطبيق أي خصم. حدّد حدًّا أكبر من 0.",
    );
  });
});
