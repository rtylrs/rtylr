import { GuideMarker } from '@voxire/guide';
import { canAnyEffectiveAccess } from '@voxire/permissions';
import { GuideBeside } from '../../../shared/components/GuideBeside';
import React, { useRef, useState } from 'react';
import { uploadAsset } from '@voxire/api';
import { HelmetContainer } from '@voxire/components';
import { cdnImageUrl } from '@voxire/config';
import { useNavigate, useRouterState } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';
import { ImagePlus, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { Button, Input, Select } from '../../../shared/components/ui';
import { useCategories } from '../../../modules/erp/features/categories/useCategories';
import { useMenuStore } from '../../../shared/stores/menuStore';
import {
  useCreateMenuItem,
  useGetMenu,
  useUpdateMenuItem,
} from '../../../shared/hooks/queries/useMenu';
import {
  MAX_PREP_MINUTES,
  parsePrepMinutes,
  useBranchMenuItems,
  useUpsertBranchMenuItem,
} from '../../../shared/hooks/queries/useMenuBuilder';
import { useUserStore } from '../../../shared/stores/userStore';

interface StoreItemDetailsLike {
  name?: string;
  description?: string;
  price?: string | number;
  sku?: string;
  stock?: number;
  image?: string;
  isActive?: boolean;
  isAvailable?: boolean;
  categoryId?: string;
  category?: string;
  menuItems?: StoreItemLike[];
}

interface StoreItemLike {
  _id?: string;
  itemId?: string;
  type?: string;
  name?: string;
  details?: StoreItemDetailsLike;
}

function generateSku(name: string): string {
  const base = name
    .toUpperCase()
    .replace(/[^A-Z0-9]+/g, '-')
    .replace(/^-|-$/g, '')
    .slice(0, 12);
  const suffix = Math.random().toString(36).slice(2, 6).toUpperCase();
  return `${base || 'ITEM'}-${suffix}`;
}

function normalizeSearchId(value: unknown): string | null {
  if (typeof value === 'number' && Number.isFinite(value)) {
    return String(value);
  }
  if (typeof value !== 'string') return null;
  let trimmed = value.trim();
  if (!trimmed) return null;
  // TanStack Router JSON-encodes numeric strings (e.g. ?itemId=%2226%22).
  // Strip outer JSON quotes if a raw query string value reaches this helper.
  if (trimmed.length >= 2 && trimmed.startsWith('"') && trimmed.endsWith('"')) {
    try {
      const parsed: unknown = JSON.parse(trimmed);
      if (typeof parsed === 'string' || typeof parsed === 'number') {
        trimmed = String(parsed).trim();
      }
    } catch {
      trimmed = trimmed.slice(1, -1).trim();
    }
  }
  return trimmed || null;
}

function readItemId(search: unknown, searchStr: string): string | null {
  if (search && typeof search === 'object' && 'itemId' in search) {
    const parsed = normalizeSearchId((search as { itemId?: unknown }).itemId);
    if (parsed) return parsed;
  }
  return normalizeSearchId(new URLSearchParams(searchStr).get('itemId'));
}

/** What the form showed before anybody typed, to tell which fields were changed. */
const BLANK = { name: '', description: '', price: '', stock: '0', isAvailable: true };

/** A number of 0 or more, or null: an empty field is not a 0. */
function parseAmount(value: string): number | null {
  const amount = Number(value);
  return value.trim() !== '' && Number.isFinite(amount) && amount >= 0 ? amount : null;
}

const CreateItem: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const search = useRouterState({ select: (s) => s.location.search });
  const searchStr = useRouterState({ select: (s) => s.location.searchStr });
  const { user } = useUserStore();
  const canEditItem = canAnyEffectiveAccess(user?.effectiveAccess, [
    'menu:menus:edit',
    'menu:items:edit',
  ]);
  const { items } = useMenuStore();
  const itemId = readItemId(search, searchStr);

  // Ensure items are loaded even when `/create-item?itemId=...` is opened directly.
  useGetMenu(user?.id ? String(user.id) : null, !itemId);

  const createMenuItem = useCreateMenuItem();
  const updateMenuItem = useUpdateMenuItem();
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const hydratedItemIdRef = useRef<string | null>(null);
  const loadedRef = useRef(BLANK);

  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [sku, setSku] = useState('');
  const [price, setPrice] = useState('');
  const [stock, setStock] = useState('0');
  const [imageUrl, setImageUrl] = useState('');
  const [imageDirty, setImageDirty] = useState(false);
  const [uploadingPhoto, setUploadingPhoto] = useState(false);
  const [isAvailable, setIsAvailable] = useState(true);
  const [prepDraft, setPrepDraft] = useState<string | null>(null);
  // '' is no category. Sent on an edit only once changed, so a list that did
  // not load cannot clear the item's category.
  const [categoryId, setCategoryId] = useState('');
  const [categoryDirty, setCategoryDirty] = useState(false);
  // The saved category's name, shown while the list loads or if it failed.
  const [savedCategoryName, setSavedCategoryName] = useState('');
  const {
    data: categories = [],
    isLoading: categoriesLoading,
    isError: categoriesFailed,
  } = useCategories();
  const listedCategories = categories.filter((category) => category.id);
  const categoryListed = listedCategories.some((category) => category.id === categoryId);

  // Prep time lives on the business-wide (location 0) menu row for the item.
  const defaultBranchItems = useBranchMenuItems(0, Boolean(itemId));
  const upsertBranchItem = useUpsertBranchMenuItem({ notify: false });
  const existingDefault = itemId
    ? defaultBranchItems.data?.find((row) => row.menuItemId === itemId)
    : undefined;
  const storedPrep = existingDefault?.prepMinutes ?? null;
  const prepValue = prepDraft ?? (storedPrep != null ? String(storedPrep) : '');
  // Without the stored row a save would overwrite its other fields.
  const prepUnavailable = Boolean(itemId) && !defaultBranchItems.isSuccess;

  React.useEffect(() => {
    if (!itemId) {
      hydratedItemIdRef.current = null;
      return;
    }
    if (hydratedItemIdRef.current === itemId) return;
    let found: StoreItemLike | undefined = items.find(
      (i) => (i as StoreItemLike)._id === itemId || (i as StoreItemLike).itemId === itemId
    ) as StoreItemLike | undefined;
    if (!found) {
      for (const cat of items) {
        const candidate = cat as StoreItemLike;
        if (candidate.type === 'category' && candidate.details?.menuItems) {
          found = candidate.details.menuItems.find((i) => i._id === itemId || i.itemId === itemId);
          if (found) break;
        }
      }
    }
    if (found) {
      hydratedItemIdRef.current = itemId;
      const details = found.details;
      const loaded = { ...BLANK, name: details?.name || found.name || '' };
      if (details?.description && !details.description.startsWith('SKU ')) {
        loaded.description = details.description;
      }
      if (details?.price !== undefined) loaded.price = String(Number(details.price));
      if (details?.stock !== undefined) loaded.stock = String(Number(details.stock));
      if (details?.isActive !== undefined) loaded.isAvailable = Boolean(details.isActive);
      else if (details?.isAvailable !== undefined) {
        loaded.isAvailable = Boolean(details.isAvailable);
      }
      loadedRef.current = loaded;
      setName(loaded.name);
      setDescription(loaded.description);
      setPrice(loaded.price);
      setStock(loaded.stock);
      setIsAvailable(loaded.isAvailable);
      if (details?.sku) setSku(details.sku);
      if (details?.image && !imageDirty) setImageUrl(details.image);
      setCategoryId(details?.categoryId ?? '');
      setSavedCategoryName(details?.categoryId ? (details.category ?? '') : '');
    }
  }, [itemId, items, imageDirty]);

  const handlePhotoUpload = async (file: File | undefined) => {
    if (!file) return;
    setUploadingPhoto(true);
    try {
      const res = await uploadAsset(file, { visibility: 'public' });
      const uploaded = res.url || '';
      if (!uploaded) throw new Error('Missing uploaded URL');
      setImageUrl(uploaded);
      setImageDirty(true);
      toast.success(t('menu.photoUploaded', 'Item photo uploaded'));
    } catch (err: unknown) {
      const msg =
        (err as { message?: string })?.message ||
        t('menu.photoUploadFailed', 'Failed to upload photo');
      toast.error(msg);
    } finally {
      setUploadingPhoto(false);
    }
  };

  const isSaving =
    createMenuItem.isPending ||
    updateMenuItem.isPending ||
    upsertBranchItem.isPending ||
    uploadingPhoto;

  const savePrepMinutes = async (menuItemId: string | undefined, prep: number | null) => {
    if (!menuItemId || prepDraft === null || prepUnavailable || prep === storedPrep) return;
    try {
      await upsertBranchItem.mutateAsync({
        locationId: 0,
        menuItemId,
        existing: existingDefault,
        changes: { prepMinutes: prep },
      });
    } catch {
      toast.error(t('menu.prepTimeSaveFailed', 'Item saved, but the prep time was not saved'));
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();

    const trimmedName = name.trim();
    if (!trimmedName) {
      toast.error(t('menu.nameRequired', 'Please enter an item name'));
      return;
    }

    const loaded = loadedRef.current;
    const priceChanged = price !== loaded.price;
    const numericPrice = parseAmount(price);
    if (numericPrice === null && (!itemId || priceChanged)) {
      toast.error(t('menu.priceInvalid', 'Please enter a valid non-negative price'));
      return;
    }

    const stockChanged = stock !== loaded.stock;
    const numericStock = parseAmount(stock);
    if (itemId && stockChanged && numericStock === null) {
      toast.error(t('menu.stockInvalid', 'Enter a valid stock count of 0 or more'));
      return;
    }

    const prep = parsePrepMinutes(prepValue);
    if (prep === 'invalid') {
      toast.error(
        t('menu.prepTimeInvalid', 'Prep time must be a whole number from 0 to {{max}} minutes', {
          max: MAX_PREP_MINUTES,
        })
      );
      return;
    }

    try {
      if (itemId) {
        await updateMenuItem.mutateAsync({
          id: itemId,
          ...(name !== loaded.name ? { name: trimmedName } : {}),
          ...(priceChanged && numericPrice !== null ? { salePrice: numericPrice } : {}),
          ...(isAvailable !== loaded.isAvailable ? { isActive: isAvailable } : {}),
          ...(stockChanged && numericStock !== null ? { stock: numericStock } : {}),
          ...(description !== loaded.description ? { description: description.trim() } : {}),
          ...(imageDirty ? { imageUrl } : {}),
          ...(categoryDirty ? { categoryId: categoryId || '0' } : {}),
        });
        toast.success(t('menu.itemUpdated', 'Menu item updated and synced across your apps'));
        await savePrepMinutes(itemId, prep);
      } else {
        const created = await createMenuItem.mutateAsync({
          name: trimmedName,
          sku: sku.trim() || generateSku(trimmedName),
          salePrice: Number(price),
          ...(description.trim() ? { description: description.trim() } : {}),
          ...(imageUrl ? { imageUrl } : {}),
          ...(categoryId ? { categoryId } : {}),
        });
        toast.success(t('menu.itemCreated', 'Menu item created and synced across your apps'));
        await savePrepMinutes(created.itemId, prep);
      }
      void navigate({ to: '/menus/items', search: { menuId: 'pos-menu' } });
    } catch (err: unknown) {
      const msg =
        (err as { message?: string })?.message ||
        t('menu.itemSaveFailed', 'Failed to save menu item');
      toast.error(msg);
    }
  };

  const resolvedPreviewUrl = imageUrl ? cdnImageUrl(imageUrl) || imageUrl : '';

  return (
    <>
      <HelmetContainer title={itemId ? 'Edit item · rtylr' : 'Create item · rtylr'} />
      <div className="max-w-2xl mx-auto space-y-6">
        <div>
          <GuideBeside guide="menu.item" className="min-h-11 gap-4 pe-4">
            <h2 className="text-xl font-bold" style={{ color: 'var(--dash-text)' }}>
              {itemId
                ? t('menu.editItemTitle', 'Edit Menu Item')
                : t('menu.createItemTitle', 'Create Menu Item')}
            </h2>
          </GuideBeside>
          <p className="text-xs mt-1" style={{ color: 'var(--dash-text-muted)' }}>
            {t(
              'menu.syncHint',
              'Items saved here automatically stay in sync across Digital Menu, POS, and ERP Inventory.'
            )}
          </p>
        </div>

        <form
          onSubmit={(e) => void handleSubmit(e)}
          className="rounded-xl p-6 border space-y-4"
          style={{ background: 'var(--dash-card)', borderColor: 'var(--dash-border)' }}
        >
          <div className="space-y-1">
            <label
              htmlFor="item-name"
              className="text-xs font-semibold"
              style={{ color: 'var(--dash-text-muted)' }}
            >
              Name *
            </label>
            <Input
              id="item-name"
              type="text"
              placeholder="e.g. Iced Matcha Latte"
              value={name}
              onChange={(e) => setName(e.target.value)}
              required
            />
          </div>

          <div className="space-y-1">
            <GuideBeside
              guide="menu.item.category"
              enabled={canEditItem}
              className="min-h-11 gap-4 pe-4"
            >
              <label
                htmlFor="item-category"
                className="text-xs font-semibold"
                style={{ color: 'var(--dash-text-muted)' }}
              >
                {t('menu.categoryLabel', 'Category')}
              </label>
            </GuideBeside>
            <Select
              id="item-category"
              value={categoryId}
              disabled={categoriesLoading}
              aria-describedby={categoriesFailed ? 'item-category-error' : undefined}
              onChange={(e) => {
                setCategoryId(e.target.value);
                setCategoryDirty(true);
              }}
            >
              <option value="">{t('menu.noCategory', 'No category')}</option>
              {categoryId && !categoryListed ? (
                <option value={categoryId}>{savedCategoryName || categoryId}</option>
              ) : null}
              {listedCategories.map((category) => (
                <option key={category.id} value={category.id}>
                  {category.name}
                </option>
              ))}
            </Select>
            {categoriesFailed ? (
              <p
                id="item-category-error"
                className="text-xs"
                style={{ color: 'var(--status-cancelled)' }}
              >
                {t(
                  'menu.categoriesUnavailable',
                  'Categories could not load. The item keeps its category unless you change it.'
                )}
              </p>
            ) : null}
          </div>

          <div className="space-y-1">
            <label
              htmlFor="item-description"
              className="text-xs font-semibold"
              style={{ color: 'var(--dash-text-muted)' }}
            >
              {t('menu.descriptionLabel', 'Description (optional)')}
            </label>
            <textarea
              id="item-description"
              rows={2}
              placeholder={t(
                'menu.descriptionPlaceholder',
                'Short description shown on your digital menu'
              )}
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              className="w-full rounded-md border px-3 py-2 text-sm focus:outline-none focus:ring-2"
              style={{
                background: 'var(--dash-bg)',
                borderColor: 'var(--dash-border)',
                color: 'var(--dash-text)',
              }}
            />
          </div>

          <div className="space-y-2">
            <GuideBeside
              guide="menu.item.photo"
              enabled={canEditItem}
              className="min-h-11 gap-4 pe-4"
            >
              <span
                className="text-xs font-semibold block"
                style={{ color: 'var(--dash-text-muted)' }}
              >
                {t('menu.itemPhoto', 'Item photo')}
              </span>
            </GuideBeside>
            <div className="flex flex-wrap items-center gap-3">
              {resolvedPreviewUrl ? (
                <img
                  src={resolvedPreviewUrl}
                  alt={name || t('menu.itemPhoto', 'Item photo')}
                  className="w-16 h-16 rounded-lg object-cover border"
                  style={{ borderColor: 'var(--dash-border)' }}
                />
              ) : (
                <div
                  className="w-16 h-16 rounded-lg border border-dashed flex items-center justify-center"
                  style={{ borderColor: 'var(--dash-border)', color: 'var(--dash-text-muted)' }}
                >
                  <ImagePlus className="w-5 h-5" />
                </div>
              )}
              <input
                ref={fileInputRef}
                type="file"
                accept="image/*"
                className="hidden"
                aria-label={t('menu.uploadPhoto', 'Upload photo')}
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  e.target.value = '';
                  void handlePhotoUpload(file);
                }}
              />
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={uploadingPhoto}
                onClick={() => fileInputRef.current?.click()}
              >
                {uploadingPhoto
                  ? t('menu.uploadingPhoto', 'Uploading...')
                  : resolvedPreviewUrl
                    ? t('menu.replacePhoto', 'Replace photo')
                    : t('menu.uploadPhoto', 'Upload photo')}
              </Button>
              {resolvedPreviewUrl && (
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  disabled={uploadingPhoto}
                  onClick={() => {
                    setImageUrl('');
                    setImageDirty(true);
                  }}
                >
                  <Trash2 className="w-3.5 h-3.5 me-1" />
                  {t('menu.removePhoto', 'Remove')}
                </Button>
              )}
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
            <div className="space-y-1">
              <GuideBeside
                guide="menu.item.price"
                enabled={canEditItem}
                className="min-h-11 gap-4 pe-4"
              >
                <label
                  htmlFor="item-price"
                  className="text-xs font-semibold"
                  style={{ color: 'var(--dash-text-muted)' }}
                >
                  Price *
                </label>
              </GuideBeside>
              <Input
                id="item-price"
                type="number"
                step="0.01"
                min="0"
                placeholder="0.00"
                value={price}
                onChange={(e) => setPrice(e.target.value)}
                required
              />
            </div>

            {!itemId ? (
              <div className="space-y-1">
                <GuideBeside
                  guide="menu.item.sku"
                  enabled={canEditItem}
                  className="min-h-11 gap-4 pe-4"
                >
                  <label
                    htmlFor="item-sku"
                    className="text-xs font-semibold"
                    style={{ color: 'var(--dash-text-muted)' }}
                  >
                    SKU (optional)
                  </label>
                </GuideBeside>
                <Input
                  id="item-sku"
                  type="text"
                  placeholder="Auto-generated if left blank"
                  value={sku}
                  onChange={(e) => setSku(e.target.value)}
                />
              </div>
            ) : (
              <div className="space-y-1">
                <GuideBeside
                  guide="menu.item.stock"
                  enabled={canEditItem}
                  className="min-h-11 gap-4 pe-4"
                >
                  <label
                    htmlFor="item-stock"
                    className="text-xs font-semibold"
                    style={{ color: 'var(--dash-text-muted)' }}
                  >
                    Stock
                  </label>
                </GuideBeside>
                <Input
                  id="item-stock"
                  type="number"
                  step="1"
                  min="0"
                  placeholder="0"
                  value={stock}
                  onChange={(e) => setStock(e.target.value)}
                />
              </div>
            )}

            <div className="space-y-1">
              <GuideBeside
                guide="menu.item.prep"
                enabled={canEditItem}
                className="min-h-11 gap-4 pe-4"
              >
                <label
                  htmlFor="item-prep-minutes"
                  className="text-xs font-semibold"
                  style={{ color: 'var(--dash-text-muted)' }}
                >
                  {t('menu.prepTimeLabel', 'Prep time (min)')}
                </label>
              </GuideBeside>
              <Input
                id="item-prep-minutes"
                type="number"
                inputMode="numeric"
                step="1"
                min="0"
                max={MAX_PREP_MINUTES}
                placeholder={t('menu.prepTimePlaceholder', 'Not set')}
                value={prepValue}
                disabled={prepUnavailable}
                onChange={(e) => setPrepDraft(e.target.value)}
              />
            </div>
          </div>

          {itemId && (
            <div className="flex items-center gap-6 pt-2">
              <label
                className="flex items-center gap-2 text-xs font-medium cursor-pointer select-none"
                style={{ color: 'var(--dash-text)' }}
              >
                <input
                  type="checkbox"
                  checked={isAvailable}
                  onChange={(e) => setIsAvailable(e.target.checked)}
                  className="rounded"
                />
                Available on menu
              </label>
              {canEditItem && <GuideMarker topic="menu.items.active" className="shrink-0" />}
            </div>
          )}

          <div
            className="flex items-center justify-end gap-3 pt-4 border-t"
            style={{ borderColor: 'var(--dash-border)' }}
          >
            <Button variant="ghost" type="button" onClick={() => window.history.back()}>
              {t('common.cancel')}
            </Button>
            <Button variant="default" type="submit" disabled={isSaving}>
              {isSaving ? t('common.saving', 'Saving...') : t('menu.saveItem')}
            </Button>
          </div>
        </form>
      </div>
    </>
  );
};

export default CreateItem;
