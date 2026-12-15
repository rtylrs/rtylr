import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import { db } from "../../../shared/services/db";
import {
  clearTestBusinessToken,
  setTestBusinessToken,
} from "../../../test/tokenHelper";
import {
  forgetReceiptPhoto,
  keepReceiptPhoto,
  receiptEntryRecorded,
  syncPendingReceiptPhotos,
  type ReceiptPhotoDeps,
} from "./receiptPhotoQueue";

function photo(name = "receipt.jpg"): File {
  return new File([new Uint8Array([1, 2, 3])], name, { type: "image/jpeg" });
}

interface TestDeps extends ReceiptPhotoDeps {
  upload: Mock<ReceiptPhotoDeps["upload"]>;
  attach: Mock<ReceiptPhotoDeps["attach"]>;
  operatorToken: Mock<ReceiptPhotoDeps["operatorToken"]>;
}

function deps(overrides: Partial<TestDeps> = {}): TestDeps {
  return {
    upload: vi.fn<ReceiptPhotoDeps["upload"]>(async () => "https://api.test/files/abc"),
    attach: vi.fn<ReceiptPhotoDeps["attach"]>(async () => undefined),
    operatorToken: vi.fn<ReceiptPhotoDeps["operatorToken"]>(() => "signed.employee.token"),
    ...overrides,
  };
}

function httpError(statusCode: number): Error & { statusCode: number } {
  return Object.assign(new Error(`HTTP ${statusCode}`), { statusCode });
}

describe("receipt photo queue", () => {
  beforeEach(async () => {
    clearTestBusinessToken();
    setTestBusinessToken(101);
    await db.registerReceipts.clear();
  });

  afterEach(() => clearTestBusinessToken());

  it("keeps a photo until its entry is recorded, then uploads and attaches it to that entry", async () => {
    const d = deps();
    await keepReceiptPhoto({
      clientEntryId: "entry-0001",
      businessId: "101",
      branchId: 4,
      photo: photo(),
    });

    await syncPendingReceiptPhotos(d);
    expect(d.upload).not.toHaveBeenCalled();

    await receiptEntryRecorded("entry-0001", "555", d);

    expect(d.upload).toHaveBeenCalledTimes(1);
    expect(d.attach).toHaveBeenCalledWith(
      "555",
      4,
      "https://api.test/files/abc",
      "101",
      "signed.employee.token",
    );
    expect(await db.registerReceipts.get("entry-0001")).toBeUndefined();
  });

  it("does nothing for an entry that has no photo", async () => {
    const d = deps();
    await receiptEntryRecorded("entry-none", "9", d);
    expect(d.upload).not.toHaveBeenCalled();
  });

  it("never sends another business's photo, even with its entry recorded", async () => {
    const d = deps();
    await keepReceiptPhoto({
      clientEntryId: "entry-b",
      businessId: "202",
      branchId: 9,
      photo: photo(),
    });
    await db.registerReceipts.update("entry-b", { entryId: "77" });

    const result = await syncPendingReceiptPhotos(d);

    expect(result).toEqual({ attached: 0, failed: 0 });
    expect(d.upload).not.toHaveBeenCalled();
    expect(await db.registerReceipts.get("entry-b")).toBeDefined();
  });

  it("keeps the photo for the next drain when the network fails", async () => {
    const d = deps({
      upload: vi.fn<ReceiptPhotoDeps["upload"]>(async () =>
        Promise.reject(new TypeError("Failed to fetch")),
      ),
    });
    await keepReceiptPhoto({
      clientEntryId: "entry-0002",
      businessId: "101",
      branchId: 4,
      photo: photo(),
    });

    await receiptEntryRecorded("entry-0002", "556", d);

    const row = await db.registerReceipts.get("entry-0002");
    expect(row?.entryId).toBe("556");
    expect(row?.lastError).toBeUndefined();
  });

  it("drops the photo when the entry already has one", async () => {
    const d = deps({
      attach: vi.fn<ReceiptPhotoDeps["attach"]>(async () => Promise.reject(httpError(409))),
    });
    await keepReceiptPhoto({
      clientEntryId: "entry-0003",
      businessId: "101",
      branchId: 4,
      photo: photo(),
    });

    await receiptEntryRecorded("entry-0003", "557", d);

    expect(await db.registerReceipts.get("entry-0003")).toBeUndefined();
  });

  it("stops sending a photo the server refuses for good, and keeps it with the reason", async () => {
    const d = deps({
      attach: vi.fn<ReceiptPhotoDeps["attach"]>(async () => Promise.reject(httpError(400))),
    });
    await keepReceiptPhoto({
      clientEntryId: "entry-0004",
      businessId: "101",
      branchId: 4,
      photo: photo(),
    });

    await receiptEntryRecorded("entry-0004", "558", d);
    await syncPendingReceiptPhotos(d);

    expect(d.attach).toHaveBeenCalledTimes(1);
    expect(
      (await db.registerReceipts.get("entry-0004"))?.lastError,
    ).toBeTruthy();
  });

  it("waits for a valid sign-in, without uploading the photo again", async () => {
    const d = deps({
      attach: vi
        .fn<ReceiptPhotoDeps["attach"]>()
        .mockRejectedValueOnce(httpError(401))
        .mockResolvedValueOnce(undefined),
    });
    await keepReceiptPhoto({
      clientEntryId: "entry-0006",
      businessId: "101",
      branchId: 4,
      photo: photo(),
    });
    await keepReceiptPhoto({
      clientEntryId: "entry-0007",
      businessId: "101",
      branchId: 4,
      photo: photo(),
    });
    await db.registerReceipts.update("entry-0007", { entryId: "561" });

    await receiptEntryRecorded("entry-0006", "560", d);

    const waiting = await db.registerReceipts.get("entry-0006");
    expect(waiting?.lastError).toBeUndefined();
    expect(waiting?.uploadedUrl).toBe("https://api.test/files/abc");
    // The other photo would get the same answer, so it is not tried yet.
    expect(d.attach).toHaveBeenCalledTimes(1);

    await syncPendingReceiptPhotos(d);

    expect(d.upload).toHaveBeenCalledTimes(2);
    expect(await db.registerReceipts.count()).toBe(0);
  });

  it("forgets the photo of an entry that was refused", async () => {
    await keepReceiptPhoto({
      clientEntryId: "entry-0005",
      businessId: "101",
      branchId: 4,
      photo: photo(),
    });
    await forgetReceiptPhoto("entry-0005");
    expect(await db.registerReceipts.get("entry-0005")).toBeUndefined();
  });
});
