import { createOneKitClient } from '@voxire/api';
import { useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';
import { MenuItemServiceClient } from '@voxire/voxie/pos/menu_item/v1/client';
import type { MenuItem } from '@voxire/voxie/pos/menu_item/v1/types';
import { usePosQueryScope } from '../../shared/hooks/usePosQueryScope';

const menuItemClient = createOneKitClient(MenuItemServiceClient, 'pos');

const EMPTY_ITEMS: MenuItem[] = [];

interface UseMenuItemsResult {
  items: MenuItem[];
  categories: string[];
  loading: boolean;
  error: string | null;
  reload: () => void;
}

export function useMenuItems(): UseMenuItemsResult {
  const { businessId, locationId } = usePosQueryScope();
  const query = useQuery({
    queryKey: ['pos-menu-items', businessId, locationId],
    queryFn: async (): Promise<MenuItem[]> => {
      const res = await menuItemClient.listPOSCatalog({});
      return res.items ?? [];
    },
    staleTime: 2 * 60 * 1000,
  });

  const items = query.data ?? EMPTY_ITEMS;
  // Stable identity while loading (EMPTY_ITEMS) and a memoized category
  // derivation instead of rebuilding the Set on every render. The server sends
  // the items in the business's category order, so the tabs keep that order.
  const categories = useMemo(
    () => Array.from(new Set(items.map((i) => i.category ?? ''))),
    [items]
  );

  return {
    items,
    categories,
    loading: query.isLoading,
    error: query.error
      ? query.error instanceof Error
        ? query.error.message
        : String(query.error)
      : null,
    reload: () => void query.refetch(),
  };
}
