import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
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

function deps(overrides: Partial<ReceiptPhotoDeps> = {}): ReceiptPhotoDeps & {
  upload: ReturnType<typeof vi.fn>;
  attach: ReturnType<typeof vi.fn>;
} {
  return {
    upload: vi.fn(async () => "https://api.test/files/abc"),
    attach: vi.fn(async () => undefined),
    ...overrides,
  } as never;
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
      upload: vi.fn(async () =>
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
      attach: vi.fn(async () => Promise.reject(httpError(409))),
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
      attach: vi.fn(async () => Promise.reject(httpError(400))),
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
