import React, { useRef, useState } from 'react';
import { motion } from 'motion/react';
import { Plus, Layers } from 'lucide-react';
import { HelmetContainer } from '@voxire/components';
import { EmptyState } from '@voxire/ui';
import { useTranslation } from 'react-i18next';
import { parseVariantAttributes, useVariants, useCreateVariant } from '../products/useVariants';
import { useProducts } from '../products/useProducts';
import { useProductChoices } from '../../shared/hooks/useProductChoices';
import PageHeader from '../../shared/components/PageHeader';
import { SkeletonRow } from '../../shared/components/Skeleton';
import { formatCurrency } from '../../shared/lib/format';
import { useErpCurrency } from '../../shared/hooks/useErpCurrency';
import StockBadge from '../../shared/components/StockBadge';
import { toast } from 'sonner';
import { pageTitle } from '../../shared/lib/pageTitle';
import { routeLabels } from '../../shared/lib/routeLabels';
import PaginationControls from '../../shared/components/PaginationControls';
import FormDialog from '../../shared/components/FormDialog';
import NumberField from '../../../../shared/components/NumberField';
import { showRefused } from '../../../../shared/components/FieldError';
import { useTypedNumber } from '../../../../shared/hooks/useTypedNumber';

const ACCENT = 'var(--erp-accent)';
const PRODUCT_PAGE_SIZE = 50;

const inputStyle: React.CSSProperties = {
  padding: '8px 12px',
  borderRadius: '8px',
  border: '1px solid var(--hub-border)',
  background: 'var(--hub-input-bg)',
  color: 'var(--hub-text)',
  fontSize: '13px',
  outline: 'none',
  width: '100%',
  boxSizing: 'border-box',
};

const Variants: React.FC = () => {
  const { t } = useTranslation('erp');
  const currency = useErpCurrency();
  const { data: variants = [], isLoading, isError, refetch } = useVariants();
  const createMut = useCreateVariant();
  const [showCreate, setShowCreate] = useState(false);
  const [newProductId, setNewProductId] = useState('');
  const [newName, setNewName] = useState('');
  const [newSku, setNewSku] = useState('');
  const [newPrice, setNewPrice] = useState('');
  const [asksPrice, setAsksPrice] = useState(false);
  const [priceProblem, setPriceProblem] = useState('');
  const readNumber = useTypedNumber();
  const priceRef = useRef<HTMLInputElement>(null);
  const createRef = useRef<HTMLButtonElement>(null);
  const [productSearch, setProductSearch] = useState('');
  const [productPage, setProductPage] = useState(1);
  const {
    data: productResult,
    isLoading: productsLoading,
    isError: productsError,
  } = useProducts({ page: productPage, pageSize: PRODUCT_PAGE_SIZE, search: productSearch });
  const products = productResult?.products ?? [];
  const { remember, optionsFor } = useProductChoices(products);
  const productOptions = optionsFor(newProductId);
  const productsHaveMore = productResult?.hasMore ?? false;
  const productsTotal = productResult?.total;

  const handleCreate = async (): Promise<void> => {
    const productId = Number(newProductId.trim());
    if (!Number.isSafeInteger(productId) || productId <= 0) {
      toast.error(t('erp.variants.productIdRequired'));
      return;
    }
    if (!newName.trim()) {
      toast.error(t('erp.variants.nameRequired'));
      return;
    }
    const price = readNumber(newPrice, { decimals: 2 });
    if ('problem' in price) {
      showRefused(() => setPriceProblem(price.problem));
      return;
    }
    if (price.value === undefined) {
      setAsksPrice(true);
      priceRef.current?.focus();
      return;
    }
    try {
      await createMut.mutateAsync({
        productId: String(productId),
        name: newName.trim(),
        sku: newSku.trim(),
        barcode: '',
        costPrice: 0,
        salePrice: price.value,
        stockQuantity: 0,
        attributes: '{}',
        isActive: true,
      });
      toast.success(t('erp.variants.created'));
      setShowCreate(false);
      setNewProductId('');
      setNewName('');
      setNewSku('');
      setNewPrice('');
      setProductSearch('');
      setProductPage(1);
    } catch {
      toast.error(t('erp.variants.createFailed'));
    }
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      className="w-full min-w-0 space-y-5"
    >
      <HelmetContainer title={pageTitle(t(routeLabels['/erp/variants'].title))} />
      <PageHeader
        guide="erp.variants"
        title={t(routeLabels['/erp/variants'].title)}
        description={t('erp.variants.subtitle')}
        actions={
          <button
            type="button"
            onClick={() => setShowCreate(true)}
            className="flex items-center gap-2 px-3 py-2 rounded-lg text-sm font-semibold"
            style={{ background: ACCENT, color: 'var(--erp-accent-foreground)' }}
          >
            <Plus size={14} /> New Variant
          </button>
        }
      />

      <div
        className="rounded-xl overflow-hidden"
        style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
      >
        <div
          className="grid px-4 py-3 text-[10px] font-semibold uppercase tracking-wider"
          style={{
            gridTemplateColumns: '2fr 1fr 1.5fr 0.8fr 0.8fr 0.8fr',
            color: 'var(--hub-text-dim)',
            borderBottom: '1px solid var(--hub-border)',
          }}
        >
          <span>{t('erp.products.variants.variant')}</span>
          <span>{t('erp.products.variants.sku')}</span>
          <span>{t('erp.variants.attributes')}</span>
          <span>{t('erp.products.variants.stock')}</span>
          <span>{t('erpCommon.price')}</span>
          <span>{t('erpCommon.status')}</span>
        </div>
        {isLoading ? (
          Array.from({ length: 4 }).map((_, i) => <SkeletonRow key={i} cols={6} />)
        ) : isError ? (
          <div
            role="alert"
            style={{ padding: 20, display: 'flex', flexDirection: 'column', gap: 12 }}
          >
            <p style={{ margin: 0, fontSize: 13, color: 'var(--hub-text)' }}>
              {t('erpErrors.generic')}
            </p>
            <button
              type="button"
              onClick={() => void refetch?.()}
              style={{
                alignSelf: 'flex-start',
                background: 'var(--hub-hover)',
                color: 'var(--hub-text-muted)',
                border: 'none',
                borderRadius: 8,
                padding: '7px 12px',
                fontSize: 12,
                fontWeight: 600,
                cursor: 'pointer',
              }}
            >
              {t('erpCommon.refresh')}
            </button>
          </div>
        ) : variants.length === 0 ? (
          <EmptyState
            icon={Layers}
            title={t('erp.variants.empty.title')}
            description={t('erp.variants.empty.description')}
            action={{ label: t('erp.variants.addVariant'), onClick: () => setShowCreate(true) }}
          />
        ) : (
          variants.map((v, i) => {
            const attributes = parseVariantAttributes(v.attributes ?? '');
            return (
              <div
                key={v.id}
                className="grid px-4 py-3 items-center"
                style={{
                  gridTemplateColumns: '2fr 1fr 1.5fr 0.8fr 0.8fr 0.8fr',
                  borderTop: i > 0 ? '1px solid var(--hub-border)' : 'none',
                }}
              >
                <span className="text-sm font-medium" style={{ color: 'var(--hub-text)' }}>
                  {v.name}
                </span>
                <span className="text-xs font-mono" style={{ color: 'var(--hub-text-muted)' }}>
                  {v.sku}
                </span>
                <div className="flex gap-1 flex-wrap">
                  {Object.entries(attributes).map(([k, val]) => (
                    <span
                      key={k}
                      className="text-[10px] px-1.5 py-0.5 rounded"
                      style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
                    >
                      {k}: {val}
                    </span>
                  ))}
                </div>
                <span className="text-sm font-semibold" style={{ color: 'var(--hub-text)' }}>
                  {v.stockQuantity}
                </span>
                <span className="text-sm font-medium" style={{ color: 'var(--hub-text)' }}>
                  {formatCurrency(v.salePrice ?? 0, currency)}
                </span>
                <StockBadge stock={v.stockQuantity ?? 0} lowStock={10} />
              </div>
            );
          })
        )}
      </div>

      <FormDialog
        guide="erp.variants.create"
        open={showCreate}
        title={t('erp.variants.newVariant')}
        onClose={() => setShowCreate(false)}
      >
        <input
          value={productSearch}
          onChange={(event) => {
            setProductSearch(event.target.value);
            setProductPage(1);
          }}
          placeholder={t('erp.variants.productSearch')}
          aria-label={t('erp.variants.productSearch')}
          style={inputStyle}
        />
        <select
          value={newProductId}
          onChange={(event) => {
            remember(event.target.value);
            setNewProductId(event.target.value);
          }}
          disabled={productsLoading || productsError || productOptions.length === 0}
          aria-label={t('erp.variants.selectProduct')}
          style={inputStyle}
        >
          <option value="">
            {productsLoading
              ? t('erp.variants.loadingProducts')
              : productsError
                ? t('erp.variants.productsUnavailable')
                : products.length === 0
                  ? t('erp.variants.noProducts')
                  : t('erp.variants.selectProduct')}
          </option>
          {productOptions.map((product) => (
            <option key={product.id} value={product.id} dir="auto">
              {product.name} {product.sku ? `(${product.sku})` : ''}
            </option>
          ))}
        </select>
        {!productsError && (productPage > 1 || productsHaveMore) && (
          <PaginationControls
            page={productPage}
            hasMore={productsHaveMore}
            itemCount={products.length}
            pageSize={PRODUCT_PAGE_SIZE}
            total={productsTotal}
            onPageChange={setProductPage}
          />
        )}
        <input
          value={newName}
          onChange={(e) => setNewName(e.target.value)}
          placeholder={t('erp.variants.namePlaceholder')}
          style={inputStyle}
        />
        <input
          value={newSku}
          onChange={(e) => setNewSku(e.target.value)}
          placeholder={t('erp.variants.skuPlaceholder')}
          style={inputStyle}
        />
        <div>
          <NumberField
            ref={priceRef}
            value={newPrice}
            onChange={(text) => {
              setNewPrice(text);
              setAsksPrice(false);
              setPriceProblem('');
            }}
            error={priceProblem}
            placeholder={t('erpCommon.price')}
            aria-label={t('erpCommon.price')}
            aria-invalid={asksPrice || undefined}
            aria-describedby={asksPrice ? 'variant-price-problem' : undefined}
            style={
              asksPrice ? { ...inputStyle, border: '1px solid var(--erp-danger)' } : inputStyle
            }
          />
          {asksPrice && (
            <>
              <p
                id="variant-price-problem"
                className="mt-1 text-xs leading-5"
                style={{ color: 'var(--hub-text)' }}
              >
                {t('erp.variants.priceBlank')}
              </p>
              <button
                type="button"
                onClick={() => {
                  setNewPrice('0');
                  setAsksPrice(false);
                  createRef.current?.focus();
                }}
                className="text-xs font-semibold underline"
                style={{ color: 'var(--hub-text)' }}
              >
                {t('erp.variants.priceUseZero')}
              </button>
            </>
          )}
        </div>
        <div className="flex gap-2 justify-end">
          <button
            type="button"
            onClick={() => setShowCreate(false)}
            className="px-3 py-2 rounded-lg text-xs"
            style={{ background: 'var(--hub-hover)', color: 'var(--hub-text-muted)' }}
          >
            {t('erpCommon.cancel')}
          </button>
          <button
            ref={createRef}
            type="button"
            onClick={handleCreate}
            disabled={createMut.isPending || !newProductId.trim() || !newName.trim()}
            className="px-3 py-2 rounded-lg text-xs font-semibold disabled:opacity-40"
            style={{ background: ACCENT, color: 'var(--erp-accent-foreground)' }}
          >
            {createMut.isPending ? t('erp.products.creating') : t('erpCommon.create')}
          </button>
        </div>
      </FormDialog>
    </motion.div>
  );
};

export default Variants;
