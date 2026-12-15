import { describe, expect, it, vi } from 'vitest';

const { createRegisterEntry, receiptEntryRecorded } = vi.hoisted(() => ({
  createRegisterEntry: vi.fn(),
  receiptEntryRecorded: vi.fn(async () => undefined),
}));

vi.mock('@voxire/voxie/pos/cash/v1/client', () => ({
  CashServiceClient: class {
    createRegisterEntry = createRegisterEntry;
  },
}));
vi.mock('../register/receipt/receiptPhotoQueue', () => ({ receiptEntryRecorded }));

import { buildRegisterEntryRequest, syncCashMovementWithApi } from './cashMovementQueueSync';

const payload = {
  branch_id: 4,
  session_id: 10,
  employee_id: 1,
  amount: 12.5,
  client_entry_id: 'entry-0101',
};

describe('Register entry receipt on sync', () => {
  it('sends the receipt reference, issuer and description', () => {
    const request = buildRegisterEntryRequest('paid_out', {
      ...payload,
      reference_number: 'INV-881',
      receipt_name: 'Hamra Hardware',
      description: 'Light bulbs',
    });
    expect(request).toMatchObject({
      referenceNumber: 'INV-881',
      receiptName: 'Hamra Hardware',
      description: 'Light bulbs',
    });
  });

  it('hands the recorded entry id to the receipt photo queue', async () => {
    createRegisterEntry.mockResolvedValueOnce({ entry: { id: '555' }, duplicate: false });

    await syncCashMovementWithApi('paid_out', payload, '101');

    expect(receiptEntryRecorded).toHaveBeenCalledWith('entry-0101', '555');
  });

  it('still counts the entry as recorded when attaching its photo fails', async () => {
    createRegisterEntry.mockResolvedValueOnce({ entry: { id: '556' }, duplicate: true });
    receiptEntryRecorded.mockRejectedValueOnce(new Error('offline'));

    await expect(syncCashMovementWithApi('paid_out', payload, '101')).resolves.toBeUndefined();
  });
});
