import React, { useId, useState } from 'react';
import { ClipboardList, PackagePlus, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import type { RegisterPurchaseOrder } from '@voxire/voxie/pos/purchase_order/v1/types';
import { matchProducts, useRegisterProductStore } from '../../../shared/stores/registerProductStore';
import type { EntrySupplier } from '../../cash-drop/cashDrawerWorkflow';
import PurchaseOrderPick from './PurchaseOrderPick';
import ReadAs from '../../../shared/components/ReadAs';
import { plainDecimal, readsTwoWays, typedDecimal } from '../../../shared/utils/amount';
import { MAX_LINES, type ArrivedGoods, type ArrivedLine } from './arrivedGoods';

interface WhatArrivedProps {
  value: ArrivedGoods;
  onChange: (goods: ArrivedGoods) => void;
  /** The supplier paid; an order can be picked only for one from the list. */
  supplier: EntrySupplier | null;
  locationId: number | null;
  /** The payment's currency, which the unit costs are in. */
  currency: string;
  disabled?: boolean;
}

/** Enough to pick from on a phone; typing more narrows the list. */
const MAX_SHOWN = 8;

const inputClass =
  'w-full h-12 px-3 rounded-lg bg-white/8 border border-pos-border text-pos-text text-base outline-none focus:border-pos-text';

let nextKey = 0;
const lineKey = () => `line-${(nextKey += 1)}`;

/** "12.000" as the cashier would type it: "12". */
function shortQuantity(quantity: string | undefined): string {
  const plain = plainDecimal(quantity ?? '');
  return plain === null ? '' : String(Number(plain));
}

/** The lines an order still expects, prefilled with what is still to come. */
export function orderLines(order: RegisterPurchaseOrder): ArrivedLine[] {
  return (order.items ?? [])
    .filter((item) => item.id && item.productId && Number(plainDecimal(item.quantityExpected ?? '') ?? 0) > 0)
    .map((item) => ({
      key: lineKey(),
      productId: item.productId ?? '',
      name: item.productName ?? '',
      unit: item.unit ?? '',
      quantity: shortQuantity(item.quantityExpected),
      unitCost: '',
      orderLineId: item.id ?? null,
    }));
}

/**
 * What arrived with a supplier payment. Products come from the list the till
 * keeps, so lines can be added offline; an open purchase order of the
 * supplier fills the lines with what it still expects, and needs a connection.
 */
const WhatArrived: React.FC<WhatArrivedProps> = ({ value, onChange, supplier, locationId, currency, disabled }) => {
  const { t, i18n } = useTranslation();
  const locale = i18n.resolvedLanguage || i18n.language;
  const asRead = (typed: string): number | null => {
    const plain = typedDecimal(typed, locale);
    return plain === null || readsTwoWays(typed, locale) ? null : Number(plain);
  };
  const products = useRegisterProductStore((s) => s.products);
  const [query, setQuery] = useState('');
  const [picking, setPicking] = useState(false);
  /** How many lines a refused order would have made, to say why it was refused. */
  const [tooBig, setTooBig] = useState<number | null>(null);
  const searchId = useId();
  const costHintId = useId();

  const full = value.lines.length >= MAX_LINES;
  const matches = full ? [] : matchProducts(products, query).slice(0, MAX_SHOWN);
  const canPickOrder = !!supplier?.id && !!locationId && !value.order;

  const setLine = (key: string, change: Partial<ArrivedLine>) =>
    onChange({ ...value, lines: value.lines.map((line) => (line.key === key ? { ...line, ...change } : line)) });

  const removeLine = (key: string) => {
    setTooBig(null);
    const lines = value.lines.filter((line) => line.key !== key);
    // An order with none of its lines left is no longer confirmed by this entry.
    const order = lines.some((line) => line.orderLineId) ? value.order : null;
    onChange({ order, lines });
  };

  const addProduct = (id: string) => {
    const product = products.find((p) => p.id === id);
    setQuery('');
    if (!product) return;
    onChange({
      ...value,
      lines: [
        ...value.lines,
        {
          key: lineKey(),
          productId: product.id,
          name: product.name,
          unit: product.unit,
          quantity: '1',
          unitCost: '',
          orderLineId: null,
        },
      ],
    });
  };

  const pickOrder = (order: RegisterPurchaseOrder) => {
    setPicking(false);
    if (!order.id) return;
    const handTyped = value.lines.filter((line) => !line.orderLineId);
    const lines = [...orderLines(order), ...handTyped];
    // Cutting lines would lose what the cashier typed, or the end of the order, without a word.
    if (lines.length > MAX_LINES) {
      setTooBig(lines.length);
      return;
    }
    setTooBig(null);
    onChange({ order: { id: order.id, number: order.poNumber || order.id }, lines });
  };

  const dropOrder = () =>
    onChange({ order: null, lines: value.lines.filter((line) => !line.orderLineId) });

  return (
    <section className="space-y-3" aria-labelledby={`${searchId}-title`}>
      <div>
        <h3 id={`${searchId}-title`} className="text-xs text-pos-muted uppercase">
          {t('register.goods.title')}
        </h3>
        <p className="text-xs text-pos-muted">{t('register.goods.hint')}</p>
      </div>

      {value.order && (
        <div className="flex items-center gap-3 rounded-lg border border-pos-border bg-white/5 p-3">
          <ClipboardList className="h-5 w-5 shrink-0 text-pos-muted" aria-hidden="true" />
          <p className="min-w-0 flex-1 truncate text-sm font-semibold text-pos-text" dir="auto">
            {t('register.goods.order', { number: value.order.number })}
          </p>
          <button
            type="button"
            disabled={disabled}
            onClick={dropOrder}
            className="h-11 shrink-0 rounded-lg bg-white/8 px-3 text-sm font-semibold text-pos-text disabled:opacity-50"
          >
            {t('register.goods.removeOrder')}
          </button>
        </div>
      )}

      {value.lines.length > 0 && (
        <ul className="space-y-2">
          {value.lines.map((line) => (
            <li key={line.key} className="space-y-2 rounded-lg border border-pos-border bg-pos-card p-3">
              <div className="flex items-start gap-2">
                <p className="min-w-0 flex-1 text-sm font-semibold text-pos-text" dir="auto">
                  {line.name}
                  {line.unit && <span className="ms-1 text-xs font-normal text-pos-muted">({line.unit})</span>}
                </p>
                <button
                  type="button"
                  disabled={disabled}
                  onClick={() => removeLine(line.key)}
                  aria-label={t('register.goods.remove', { name: line.name })}
                  className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-white/8 text-pos-text disabled:opacity-50"
                >
                  <X className="h-4 w-4" aria-hidden="true" />
                </button>
              </div>
              <div className="grid grid-cols-2 gap-2">
                <div className="min-w-0 space-y-1">
                  <label className="block space-y-1">
                    <span className="block text-xs text-pos-muted">{t('register.goods.quantity')}</span>
                    <input
                      type="text"
                      inputMode="decimal"
                      dir="ltr"
                      autoComplete="off"
                      value={line.quantity}
                      disabled={disabled}
                      aria-describedby={`${line.key}-quantity`}
                      onChange={(e) => setLine(line.key, { quantity: e.target.value })}
                      className={inputClass}
                    />
                  </label>
                  <ReadAs id={`${line.key}-quantity`} typed={line.quantity} value={asRead(line.quantity)} unit={line.unit} />
                </div>
                <div className="min-w-0 space-y-1">
                  <label className="block space-y-1">
                    <span className="block text-xs text-pos-muted">{t('register.goods.unitCost')}</span>
                    <input
                      type="text"
                      inputMode="decimal"
                      dir="ltr"
                      autoComplete="off"
                      value={line.unitCost}
                      disabled={disabled}
                      aria-describedby={`${line.key}-unitCost ${costHintId}`}
                      onChange={(e) => setLine(line.key, { unitCost: e.target.value })}
                      className={inputClass}
                    />
                  </label>
                  <ReadAs id={`${line.key}-unitCost`} typed={line.unitCost} value={asRead(line.unitCost)} unit={currency} />
                </div>
              </div>
            </li>
          ))}
        </ul>
      )}
      {value.lines.length > 0 && (
        <p id={costHintId} className="text-xs text-pos-muted">
          {t('register.goods.unitCostHint')}
        </p>
      )}

      {picking && supplier?.id && locationId ? (
        <PurchaseOrderPick
          supplierId={supplier.id}
          locationId={locationId}
          onPick={pickOrder}
          onCancel={() => setPicking(false)}
        />
      ) : (
        canPickOrder && (
          <button
            type="button"
            disabled={disabled}
            onClick={() => {
              setTooBig(null);
              setPicking(true);
            }}
            className="flex h-11 w-full items-center justify-center gap-2 rounded-lg bg-white/8 px-3 text-sm font-semibold text-pos-text disabled:opacity-50"
          >
            <ClipboardList className="h-4 w-4" aria-hidden="true" />
            {t('register.goods.pickOrder')}
          </button>
        )
      )}

      {tooBig !== null && (
        <p className="text-xs text-pos-muted" role="alert">
          {t('register.goods.orderTooBig', { count: tooBig, max: MAX_LINES })}
        </p>
      )}

      <div className="space-y-1.5">
        <label htmlFor={searchId} className="block text-xs text-pos-muted">
          {t('register.goods.addProduct')}
        </label>
        <input
          id={searchId}
          type="search"
          dir="auto"
          autoComplete="off"
          value={query}
          disabled={disabled || full}
          onChange={(e) => setQuery(e.target.value)}
          className={inputClass}
        />
        {full && <p className="text-xs text-pos-muted">{t('register.goods.full', { count: MAX_LINES })}</p>}
        {!full && query.trim() !== '' && matches.length === 0 && (
          <p className="text-xs text-pos-muted">
            {t(products.length === 0 ? 'register.goods.noProducts' : 'register.goods.noMatch')}
          </p>
        )}
        {matches.length > 0 && (
          <ul className="space-y-1.5">
            {matches.map((product) => (
              <li key={product.id}>
                <button
                  type="button"
                  disabled={disabled}
                  onClick={() => addProduct(product.id)}
                  className="flex min-h-11 w-full items-center gap-2 rounded-lg border border-pos-border bg-pos-card px-3 py-2 text-start text-pos-text hover:border-white/25 disabled:opacity-50"
                >
                  <PackagePlus className="h-4 w-4 shrink-0 text-pos-muted" aria-hidden="true" />
                  <span className="min-w-0 flex-1 truncate font-semibold" dir="auto">
                    {product.name}
                  </span>
                  {product.sku && (
                    <span className="shrink-0 text-xs text-pos-muted" dir="ltr">
                      {product.sku}
                    </span>
                  )}
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
};

export default WhatArrived;
