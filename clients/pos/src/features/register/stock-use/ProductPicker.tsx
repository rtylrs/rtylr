import React, { useId, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { useDebounce } from '@voxire/utils';
import { useTranslation } from 'react-i18next';
import { usePosQueryScope } from '../../../shared/hooks/usePosQueryScope';
import { useOfflineQueueStore } from '../../../shared/stores/offlineQueueStore';
import { findStockProducts, useStockPickStore, type StockProduct } from '../../../shared/stores/stockPickStore';

/** Shown at once; the search narrows a longer list down. */
const MOST_SHOWN = 30;
const NONE: StockProduct[] = [];

interface ProductPickerProps {
  value: StockProduct | null;
  onChange: (product: StockProduct | null) => void;
  disabled?: boolean;
}

function matching(products: readonly StockProduct[], words: string): StockProduct[] {
  const wanted = words.toLocaleLowerCase();
  return products.filter(
    (product) =>
      product.name.toLocaleLowerCase().includes(wanted) || product.sku.toLocaleLowerCase().includes(wanted)
  );
}

/**
 * Finds the product or menu item. What the till kept answers at once and
 * offline; online the server adds what the till did not keep.
 */
const ProductPicker: React.FC<ProductPickerProps> = ({ value, onChange, disabled = false }) => {
  const { t } = useTranslation();
  const { businessId, locationId } = usePosQueryScope();
  const online = useOfflineQueueStore((s) => s.online);
  const kept = useStockPickStore((s) => (s.locationId === locationId ? s.products : NONE));
  const { loading, failed, refresh } = useStockPickStore();
  const [search, setSearch] = useState('');
  const words = search.trim();
  const asked = useDebounce(words, 250);
  const found = useQuery({
    queryKey: ['pos-stock-products', businessId, locationId, asked],
    queryFn: async () => (await findStockProducts(Number(locationId), asked)).products,
    enabled: Boolean(online && businessId && locationId && asked),
    staleTime: 60 * 1000,
    retry: 1,
  });
  const id = useId();

  if (value) {
    return (
      <div className="space-y-1.5">
        <div className="text-xs text-pos-muted uppercase">{t('register.stock.product')}</div>
        <div className="flex items-center justify-between gap-3 rounded-lg border border-pos-border bg-white/8 px-3 py-2">
          <span className="min-w-0 break-words text-base font-semibold text-pos-text">
            <bdi>{value.name}</bdi>
          </span>
          <button
            type="button"
            disabled={disabled}
            onClick={() => onChange(null)}
            className="h-11 shrink-0 rounded-lg px-3 text-sm font-semibold text-pos-text underline disabled:opacity-50"
          >
            {t('register.stock.changeProduct')}
          </button>
        </div>
      </div>
    );
  }

  const local = matching(kept, words);
  const products = (words && words === asked && found.data ? found.data : local).slice(0, MOST_SHOWN);
  const reading = products.length === 0 && (loading || found.isFetching || words !== asked);
  return (
    <div className="space-y-1.5">
      <label htmlFor={id} className="block text-xs text-pos-muted uppercase">
        {t('register.stock.product')}
      </label>
      <input
        id={id}
        type="search"
        autoComplete="off"
        value={search}
        disabled={disabled}
        placeholder={t('register.stock.searchProduct')}
        onChange={(event) => setSearch(event.target.value)}
        onKeyDown={(event) => {
          // Enter picks the only match instead of sending a form without a product.
          if (event.key !== 'Enter') return;
          event.preventDefault();
          if (products.length === 1) onChange(products[0]);
        }}
        className="w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-pos-text"
      />
      {products.length > 0 ? (
        <ul
          aria-label={t('register.stock.products')}
          className="max-h-60 overflow-y-auto rounded-lg border border-pos-border divide-y divide-pos-border"
        >
          {products.map((product) => (
            <li key={product.id}>
              <button
                type="button"
                disabled={disabled}
                onClick={() => {
                  onChange(product);
                  setSearch('');
                }}
                className="flex min-h-12 w-full items-center justify-between gap-3 px-3 py-2 text-start text-base text-pos-text hover:bg-white/8"
              >
                <bdi className="min-w-0 break-words">{product.name}</bdi>
                {product.sku && (
                  <bdi className="shrink-0 text-xs text-pos-muted" dir="ltr">
                    {product.sku}
                  </bdi>
                )}
              </button>
            </li>
          ))}
        </ul>
      ) : reading ? (
        <p role="status" className="text-sm text-pos-muted">
          {t('register.stock.loadingProducts')}
        </p>
      ) : kept.length === 0 && (failed || !online) ? (
        <div role="alert" className="flex flex-wrap items-center gap-3">
          <p className="text-sm text-pos-muted">{t('register.stock.productsFailed')}</p>
          <button
            type="button"
            onClick={() => locationId && void refresh(locationId)}
            className="h-11 rounded-lg border border-pos-border px-3 text-sm font-semibold text-pos-text"
          >
            {t('register.retryTypes')}
          </button>
        </div>
      ) : (
        <p role="status" className="text-sm text-pos-muted">
          {t(words ? 'register.stock.noMatch' : 'register.stock.noProducts')}
        </p>
      )}
    </div>
  );
};

export default ProductPicker;
