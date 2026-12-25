import { createOneKitClient } from '@voxire/api';
import { useQuery } from '@tanstack/react-query';
import { SupplierServiceClient } from '@voxire/voxie/erp/supplier/v1/client';

// ERP is a foreign domain: read-only, caller-scoped client id.
const supplierClient = createOneKitClient(SupplierServiceClient, 'finance');

const PAGE_SIZE = 200;
const MAX_PAGES = 25;

export interface ErpSupplierOption {
  id: string;
  name: string;
}

export const ERP_SUPPLIER_OPTIONS_KEY = ['erp', 'suppliers', 'options'] as const;

/**
 * The business's active Operations suppliers, by name, for an expense's
 * supplier picker.
 *
 * Degrade: a member who cannot read Operations suppliers, or a failed read,
 * yields null so the picker is replaced by a note instead of an empty list.
 */
export function useErpSuppliers() {
  return useQuery<ErpSupplierOption[] | null>({
    queryKey: ERP_SUPPLIER_OPTIONS_KEY,
    queryFn: async (): Promise<ErpSupplierOption[] | null> => {
      const options: ErpSupplierOption[] = [];
      try {
        for (let page = 1; page <= MAX_PAGES; page += 1) {
          const res = await supplierClient.listSuppliers({ page, pageSize: PAGE_SIZE });
          const rows = res.suppliers ?? [];
          for (const s of rows) {
            if (s.id && s.isActive !== false) options.push({ id: s.id, name: s.name ?? '' });
          }
          if (!res.hasMore || rows.length === 0) break;
        }
      } catch {
        return null;
      }
      return options.sort((a, b) => a.name.localeCompare(b.name));
    },
    staleTime: 5 * 60 * 1000,
    retry: false,
  });
}
