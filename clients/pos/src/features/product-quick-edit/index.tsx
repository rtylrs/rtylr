import { createOneKitClient } from '@voxire/api';
import React, { useEffect, useMemo, useState } from 'react';
import { AlertTriangle, Package } from 'lucide-react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { MenuItemServiceClient } from '@voxire/voxie/pos/menu_item/v1/client';
import type { MenuItem } from '@voxire/voxie/pos/menu_item/v1/types';
import ScreenLayout from '../../layouts/ScreenLayout';
import SearchBar from '../../shared/components/SearchBar';
import Skeleton from '../../shared/components/Skeleton';
import EmptyState from '../../shared/components/EmptyState';
import { useMenuItems } from '../menu-items/useMenuItems';
import { formatCurrency } from '../../shared/utils/format';
import { TranslatableError, errorText } from '../../shared/utils/translatableError';

const menuItemClient = createOneKitClient(MenuItemServiceClient, 'pos');

interface Fields {
  price?: number;
  stock?: number;
  available: boolean;
}

function fieldsOf(item: MenuItem, over?: Partial<Fields>): Fields {
  return {
    price: item.salePrice ?? 0,
    // The server leaves a stock of 0 out of its answer.
    stock: item.stock ?? (item.trackInventory === true ? 0 : undefined),
    available: item.isActive !== false,
    ...over,
  };
}

/** The fields of an edit that differ from what is there. */
function changedFields(edit: Partial<Fields>, current: Fields): Partial<Fields> {
  return Object.fromEntries(
    Object.entries(edit).filter(([field, value]) => value !== current[field as keyof Fields])
  );
}

const ProductQuickEditScreen: React.FC = () => {
  const { t } = useTranslation();
  const { items, loading, error, reload } = useMenuItems();
  const [search, setSearch] = useState('');
  // Only what the cashier typed. Every other field is read from the items, so a
  // reload shows it as sales and colleagues have left it.
  const [edits, setEdits] = useState<Record<string, Partial<Fields>>>({});
  // What was just saved, shown until the reloaded items carry it.
  const [saved, setSaved] = useState<Record<string, Partial<Fields>>>({});

  useEffect(() => {
    setSaved((prev) => (Object.keys(prev).length > 0 ? {} : prev));
  }, [items]);

  const searchTerm = search.trim().toLowerCase();
  const filtered = useMemo(
    () => items.filter((it) => !searchTerm || (it.name ?? '').toLowerCase().includes(searchTerm)),
    [items, searchTerm]
  );

  // A value set back to the one on the item is no edit: it follows the reloads again.
  const update = (item: MenuItem, edit: Partial<Fields>) => {
    const id = item.id ?? '';
    setEdits((prev) => ({
      ...prev,
      [id]: changedFields({ ...prev[id], ...edit }, fieldsOf(item, saved[id])),
    }));
  };

  const save = async (item: MenuItem) => {
    const id = item.id ?? '';
    const before = fieldsOf(item, saved[id]);
    const after = { ...before, ...edits[id] };
    const priceChanged = after.price !== before.price;
    const stockChanged = after.stock !== before.stock;
    try {
      if (!id) {
        throw new TranslatableError(
          'Select a valid product before saving.',
          'productQuickEdit.errors.invalidProduct'
        );
      }
      // Reject invalid input instead of silently publishing a free/untracked
      // product (Number('') === 0).
      if (
        priceChanged &&
        (!Number.isFinite(after.price) || after.price == null || after.price < 0)
      ) {
        throw new TranslatableError(
          'Enter a valid price before saving.',
          'productQuickEdit.errors.invalidPrice'
        );
      }
      if (
        stockChanged &&
        (!Number.isFinite(after.stock) || after.stock == null || after.stock < 0)
      ) {
        throw new TranslatableError(
          'Enter a valid stock count before saving.',
          'productQuickEdit.errors.invalidStock'
        );
      }
      // The server keeps what is left out. An old copy of the stock would undo a sale.
      await menuItemClient.updateMenuItem({
        id,
        body: {
          ...(priceChanged ? { salePrice: after.price } : {}),
          ...(stockChanged ? { stock: after.stock } : {}),
          ...(after.available !== before.available ? { isActive: after.available } : {}),
        },
      });
      setSaved((prev) => ({ ...prev, [id]: after }));
      // Keeps what was typed while the save was running.
      setEdits((prev) => ({
        ...prev,
        [id]: changedFields(prev[id] ?? {}, after),
      }));
      toast.success(t('productQuickEdit.updated', { name: item.name }));
      reload();
    } catch (error) {
      toast.error(errorText(error, t, 'productQuickEdit.errors.updateFailed'));
    }
  };

  return (
    <ScreenLayout title={t('productQuickEdit.title')}>
      <div className="p-5 space-y-4 max-w-5xl">
        <SearchBar value={search} onChange={setSearch} placeholder={t('pos.products.searchProducts')} />
        {loading ? (
          <Skeleton rows={8} />
        ) : error ? (
          <EmptyState
            icon={AlertTriangle}
            title={t('productQuickEdit.loadFailed')}
            message={error}
          />
        ) : filtered.length === 0 ? (
          <EmptyState icon={Package} title={t('productQuickEdit.empty')} />
        ) : (
          <table className="w-full text-sm">
            <thead>
              <tr className="text-start text-xs text-pos-muted uppercase border-b border-pos-border">
                <th className="py-2">{t('productQuickEdit.columns.item')}</th>
                <th className="py-2">{t('productQuickEdit.columns.current')}</th>
                <th className="py-2">{t('productQuickEdit.columns.newPrice')}</th>
                <th className="py-2">{t('productQuickEdit.columns.stock')}</th>
                <th className="py-2">{t('productQuickEdit.columns.available')}</th>
                <th className="py-2"></th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((it) => {
                const itemId = it.id ?? '';
                const draft = fieldsOf(it, { ...saved[itemId], ...edits[itemId] });
                return (
                  <tr key={itemId} className="border-b border-pos-border">
                    <td className="py-2 text-pos-text">{it.name}</td>
                    <td className="py-2 text-pos-muted">{formatCurrency(it.salePrice ?? 0)}</td>
                    <td className="py-2">
                      <input
                        type="number"
                        value={draft.price ?? ''}
                        onChange={(e) =>
                          update(it, {
                            price: e.target.value ? Number(e.target.value) : undefined,
                          })
                        }
                        className="h-10 w-24 rounded-lg bg-white/8 border border-pos-border px-2 text-pos-text"
                      />
                    </td>
                    <td className="py-2">
                      <input
                        type="number"
                        value={draft.stock ?? ''}
                        onChange={(e) =>
                          update(it, {
                            stock: e.target.value ? Number(e.target.value) : undefined,
                          })
                        }
                        className="h-10 w-20 rounded-lg bg-white/8 border border-pos-border px-2 text-pos-text"
                      />
                    </td>
                    <td className="py-2">
                      <input
                        type="checkbox"
                        checked={draft.available}
                        onChange={(e) => update(it, { available: e.target.checked })}
                        className="w-5 h-5"
                      />
                    </td>
                    <td className="py-2">
                      <button
                        onClick={() => save(it)}
                        className="h-10 px-4 rounded-lg bg-pos-text text-pos-bg font-semibold text-xs"
                      >
                        {t('common.save')}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
    </ScreenLayout>
  );
};

export default ProductQuickEditScreen;
