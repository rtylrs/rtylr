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
import { useEmployeeSessionStore } from "../../../shared/stores/employeeSessionStore";

/**
 * A receipt photo always goes through the device first: it is kept here under
 * its entry's client id, and uploaded and attached once the server has
 * recorded the entry. Online that is a moment later; offline it is whenever
 * the entry syncs (decision 22). The server only ever fills an empty photo
 * slot, so a retried attach never replaces anything.
 */

const cashClient = createOneKitClient(CashServiceClient, "pos");

export interface ReceiptPhotoDeps {
  upload: (photo: File, businessId: string) => Promise<string>;
  attach: (
    entryId: string,
    branchId: number,
    url: string,
    businessId: string,
    operatorToken: string | null,
  ) => Promise<void>;
  /** The PIN sign-in of whoever is at the till now, if anyone. */
  operatorToken: () => string | null;
}

const defaultDeps: ReceiptPhotoDeps = {
  upload: async (photo, businessId) =>
    (await uploadAsset(photo, { visibility: "private", expectedBusinessId: businessId })).url,
  attach: async (entryId, branchId, url, businessId, operatorToken) => {
    await cashClient.attachRegisterReceipt(
      {
        id: entryId,
        branchId: String(branchId),
        attachmentUrl: url,
        ...(operatorToken ? { operatorToken } : {}),
      },
      { headers: { [BUSINESS_ID_HEADER]: businessId } },
    );
  },
  operatorToken: () =>
    useEmployeeSessionStore.getState().employee?.operatorToken ?? null,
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

/**
 * Drops the photos kept for entries that were discarded from the offline queue
 * before the server recorded them. A photo whose entry was recorded is kept:
 * it still belongs to that entry.
 */
export async function forgetUnrecordedReceiptPhotos(
  clientEntryIds: readonly string[],
): Promise<void> {
  if (clientEntryIds.length === 0) return;
  const rows = await db.registerReceipts.bulkGet([...clientEntryIds]);
  const orphaned = rows
    .filter((row): row is RegisterReceiptPhoto => row !== undefined && !row.entryId)
    .map((row) => row.clientEntryId);
  if (orphaned.length > 0) await db.registerReceipts.bulkDelete(orphaned);
}

type DrainResult = {
  attached: number;
  failed: number;
  /** Set when the connection failed on a photo that can go on the next try. */
  tryAgain?: boolean;
};

// Set by every trigger and cleared when a drain starts. A trigger that arrives
// while a drain is running joins it, so the flag is still set when that drain
// is released, and one more drain runs: a photo recorded meanwhile is not left
// for the next reconnect.
let drainRequested = false;

/** Attaches every photo of the active business whose entry is recorded. */
export function syncPendingReceiptPhotos(
  deps: ReceiptPhotoDeps = defaultDeps,
): Promise<DrainResult> {
  drainRequested = true;
  return runExclusiveDrain("register-receipts", () => {
    drainRequested = false;
    return drainOnce(deps);
  }).then(async (result) => {
    if (!drainRequested) return result;
    const more = await syncPendingReceiptPhotos(deps);
    return {
      attached: result.attached + more.attached,
      failed: result.failed + more.failed,
      ...(more.tryAgain ? { tryAgain: true } : {}),
    };
  });
}

async function drainOnce(deps: ReceiptPhotoDeps): Promise<DrainResult> {
  const result: DrainResult = { attached: 0, failed: 0 };
  const businessId = getActiveDrainBusinessId();
  if (!businessId) return result;
  const waiting = await db.registerReceipts
    .where("businessId")
    .equals(businessId)
    .toArray();
  for (const row of waiting) {
    if (getActiveDrainBusinessId() !== businessId) break;
    if (!row.entryId || row.lastError) continue;
    try {
      if (!(await attachOne(row, row.entryId, businessId, deps))) break;
      await db.registerReceipts.delete(row.clientEntryId);
      result.attached += 1;
    } catch (error) {
      result.failed += 1;
      const status = statusOf(error);
      if (status === 409) {
        await db.registerReceipts.delete(row.clientEntryId);
      } else if (status === 401) {
        // The sign-in expired. Every other photo would get the same answer,
        // so they all wait for the next sign-in, which drains again.
        break;
      } else if (status === 403) {
        // The person at the till cannot attach at this photo's location. A
        // photo for another location may still go through, so only this one
        // waits for a sign-in that can.
        continue;
      } else if (isRetryableTransportError(error)) {
        result.tryAgain = true;
      } else {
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
}

async function attachOne(
  row: RegisterReceiptPhoto,
  entryId: string,
  businessId: string,
  deps: ReceiptPhotoDeps,
): Promise<boolean> {
  let url = row.uploadedUrl;
  if (!url) {
    const file = new File([row.photo], row.fileName, {
      type: row.photo.type || "image/jpeg",
    });
    url = await deps.upload(file, businessId);
    await db.registerReceipts.update(row.clientEntryId, { uploadedUrl: url });
  }
  if (getActiveDrainBusinessId() !== businessId) return false;
  await deps.attach(entryId, row.branchId, url, businessId, deps.operatorToken());
  return true;
}

function statusOf(error: unknown): number | undefined {
  if (!error || typeof error !== "object" || !("statusCode" in error)) return undefined;
  const status = (error as { statusCode?: unknown }).statusCode;
  return typeof status === "number" ? status : undefined;
}
