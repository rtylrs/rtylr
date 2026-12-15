import {
  BUSINESS_ID_HEADER,
  createOneKitClient,
  getOneKitErrorMessage,
  uploadAsset,
} from "@voxire/api";
import { CashServiceClient } from "@voxire/voxie/pos/cash/v1/client";
import { db, type RegisterReceiptPhoto } from "../../../shared/services/db";
import { isRetryableTransportError } from "../../../shared/utils/errorClassify";
import { runExclusiveDrain } from "../../offline-queue/drainGuard";
import { getActiveDrainBusinessId } from "../../offline-queue/queueBusinessGuard";

/**
 * A receipt photo always goes through the device first: it is kept here under
 * its entry's client id, and uploaded and attached once the server has
 * recorded the entry. Online that is a moment later; offline it is whenever
 * the entry syncs (decision 22). The server only ever fills an empty photo
 * slot, so a retried attach never replaces anything.
 */

const cashClient = createOneKitClient(CashServiceClient, "pos");

export interface ReceiptPhotoDeps {
  upload: (photo: File) => Promise<string>;
  attach: (
    entryId: string,
    branchId: number,
    url: string,
    businessId: string,
  ) => Promise<void>;
}

const defaultDeps: ReceiptPhotoDeps = {
  upload: async (photo) =>
    (await uploadAsset(photo, { visibility: "private" })).url,
  attach: async (entryId, branchId, url, businessId) => {
    await cashClient.attachRegisterReceipt(
      { id: entryId, branchId: String(branchId), attachmentUrl: url },
      { headers: { [BUSINESS_ID_HEADER]: businessId } },
    );
  },
};

/** Keeps the photo for an entry that is about to be recorded. */
export async function keepReceiptPhoto(params: {
  clientEntryId: string;
  businessId: string;
  branchId: number;
  photo: File;
}): Promise<void> {
  await db.registerReceipts.put({
    clientEntryId: params.clientEntryId,
    businessId: params.businessId,
    branchId: params.branchId,
    photo: params.photo,
    fileName: params.photo.name || "receipt.jpg",
    createdAt: Date.now(),
  });
}

/** Drops a kept photo whose entry was refused, so it never waits forever. */
export async function forgetReceiptPhoto(clientEntryId: string): Promise<void> {
  await db.registerReceipts.delete(clientEntryId);
}

/**
 * Called once the server has recorded an entry (at once or from the offline
 * queue). A photo waiting for that entry is uploaded and attached.
 */
export async function receiptEntryRecorded(
  clientEntryId: string,
  entryId: string,
  deps: ReceiptPhotoDeps = defaultDeps,
): Promise<void> {
  const updated = await db.registerReceipts.update(clientEntryId, { entryId });
  if (updated) await syncPendingReceiptPhotos(deps);
}

/** Attaches every photo of the active business whose entry is recorded. */
export function syncPendingReceiptPhotos(
  deps: ReceiptPhotoDeps = defaultDeps,
): Promise<{ attached: number; failed: number }> {
  return runExclusiveDrain("register-receipts", async () => {
    const result = { attached: 0, failed: 0 };
    const businessId = getActiveDrainBusinessId();
    if (!businessId) return result;
    const waiting = await db.registerReceipts
      .where("businessId")
      .equals(businessId)
      .toArray();
    for (const row of waiting) {
      if (!row.entryId || row.lastError) continue;
      try {
        await attachOne(row, row.entryId, businessId, deps);
        await db.registerReceipts.delete(row.clientEntryId);
        result.attached += 1;
      } catch (error) {
        result.failed += 1;
        if (isAlreadyAttached(error)) {
          await db.registerReceipts.delete(row.clientEntryId);
        } else if (!isRetryableTransportError(error)) {
          // A refusal that will not change on retry (a link the server does
          // not accept, an entry it cannot find) stays on the device with its
          // reason instead of being sent again on every reconnect.
          await db.registerReceipts.update(row.clientEntryId, {
            lastError: getOneKitErrorMessage(error, "Receipt photo refused"),
          });
        }
      }
    }
    return result;
  });
}

async function attachOne(
  row: RegisterReceiptPhoto,
  entryId: string,
  businessId: string,
  deps: ReceiptPhotoDeps,
): Promise<void> {
  const file = new File([row.photo], row.fileName, {
    type: row.photo.type || "image/jpeg",
  });
  const url = await deps.upload(file);
  await deps.attach(entryId, row.branchId, url, businessId);
}

function isAlreadyAttached(error: unknown): boolean {
  return (
    !!error &&
    typeof error === "object" &&
    "statusCode" in error &&
    (error as { statusCode?: unknown }).statusCode === 409
  );
}
