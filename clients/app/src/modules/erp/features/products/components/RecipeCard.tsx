import React, { useId, useMemo, useState } from 'react';
import { ChefHat, Plus, X } from 'lucide-react';
import { toast } from 'sonner';
import { useTranslation } from 'react-i18next';
import { useProducts, type Product } from '../useProducts';
import {
  isRecipeQuantity,
  recipeSaveErrorKey,
  useRecipe,
  useSaveRecipe,
  type Recipe,
} from '../useRecipe';
import NumberField from '../../../../../shared/components/NumberField';
import { useTypedNumber } from '../../../../../shared/hooks/useTypedNumber';
import { readsTwoWays } from '../../../../../shared/lib/amountText';
import { Skeleton } from '../../../shared/components/Skeleton';

const ACCENT = 'var(--erp-accent)';
const SEARCH_PAGE_SIZE = 20;

// 16px keeps iOS from zooming into the field on focus.
const fieldStyle: React.CSSProperties = {
  minHeight: '44px',
  padding: '8px 10px',
  borderRadius: '8px',
  border: '1px solid var(--hub-border)',
  background: 'var(--hub-input-bg)',
  color: 'var(--hub-text)',
  fontSize: '16px',
  outline: 'none',
  boxSizing: 'border-box',
};

type ReadQuantity = { value: number; problem?: undefined } | { value?: undefined; problem: string };

/**
 * Reads a quantity as typed, with the three decimals the stock keeps, or says why it cannot.
 *
 * Recipes used to take every comma for a decimal mark, so "1,500" was one and a half in every
 * language. Reading it as 1500 now would take a thousand times more from the stock.
 */
function useRecipeQuantity(): (typed: string) => ReadQuantity {
  const { t } = useTranslation();
  const readNumber = useTypedNumber();
  return (typed) => {
    if (readsTwoWays(typed, ',')) return { problem: t('common.typedNumber.twoWays') };
    const read = readNumber(typed, { decimals: 3 });
    return 'value' in read && isRecipeQuantity(read.value)
      ? { value: read.value }
      : { problem: t('erp.products.recipe.errors.invalidQuantity') };
  };
}

interface DraftLine {
  ingredientProductId: string;
  name: string;
  unit: string;
  tracksInventory: boolean;
  quantity: string;
}

interface RecipeCardProps {
  productId: string;
  productUnit: string;
  canEdit: boolean;
}

const RecipeCard: React.FC<RecipeCardProps> = ({ productId, productUnit, canEdit }) => {
  const { t } = useTranslation();
  const headingId = useId();
  const { data: recipe, isLoading, isError, refetch } = useRecipe(productId);
  // Kept here, not in the editor: the editor remounts when the newer version
  // loads, and the notice has to outlive that until the user edits again.
  const [conflict, setConflict] = useState(false);

  return (
    <section
      aria-labelledby={headingId}
      className="rounded-xl p-4 sm:p-5"
      style={{ background: 'var(--hub-card)', border: '1px solid var(--hub-border)' }}
    >
      <h3
        id={headingId}
        className="text-sm font-semibold flex items-center gap-2"
        style={{ color: 'var(--hub-text)' }}
      >
        <ChefHat size={14} style={{ color: ACCENT }} aria-hidden="true" />
        {t('erp.products.recipe.title')}
      </h3>
      <p className="text-xs mt-1 mb-3" style={{ color: 'var(--hub-text-muted)' }}>
        {t('erp.products.recipe.hint', { unit: productUnit || t('erp.products.recipe.oneUnit') })}
      </p>
      {isLoading ? (
        <Skeleton className="h-24 w-full" />
      ) : isError || !recipe ? (
        <div role="alert" className="text-xs" style={{ color: 'var(--erp-danger)' }}>
          <p>{t('erp.products.recipe.loadFailed')}</p>
          <button
            type="button"
            onClick={() => void refetch()}
            className="mt-1 underline"
            style={{ minHeight: '44px' }}
          >
            {t('erp.products.retry')}
          </button>
        </div>
      ) : (
        <RecipeEditor
          key={recipe.version ?? 0}
          productId={productId}
          recipe={recipe}
          canEdit={canEdit}
          conflict={conflict}
          onConflict={() => {
            setConflict(true);
            void refetch();
          }}
          onEdit={() => setConflict(false)}
        />
      )}
    </section>
  );
};

function toDraft(recipe: Recipe): DraftLine[] {
  return (recipe.lines ?? []).map((line) => ({
    ingredientProductId: line.ingredientProductId ?? '',
    name: line.ingredientName ?? '',
    unit: line.ingredientUnit ?? '',
    tracksInventory: line.ingredientTracksInventory ?? false,
    quantity: String(line.quantity ?? ''),
  }));
}

interface RecipeEditorProps {
  productId: string;
  recipe: Recipe;
  canEdit: boolean;
  conflict: boolean;
  onConflict: () => void;
  onEdit: () => void;
}

const CONFLICT_KEY = 'erp.products.recipe.errors.conflict';

const RecipeEditor: React.FC<RecipeEditorProps> = ({
  productId,
  recipe,
  canEdit,
  conflict,
  onConflict,
  onEdit,
}) => {
  const { t } = useTranslation();
  const saved = useMemo(() => toDraft(recipe), [recipe]);
  const [lines, setLines] = useState<DraftLine[]>(saved);
  const [refusalKey, setRefusalKey] = useState<string | null>(null);
  const errorKey = conflict ? CONFLICT_KEY : refusalKey;
  const saveRecipe = useSaveRecipe(productId);

  const readQuantity = useRecipeQuantity();
  const quantities = lines.map((line) => readQuantity(line.quantity));
  const allValid = quantities.every((quantity) => quantity.problem === undefined);
  const dirty =
    lines.length !== saved.length ||
    lines.some(
      (line, i) =>
        line.ingredientProductId !== saved[i]?.ingredientProductId ||
        quantities[i]?.value !== recipe.lines?.[i]?.quantity
    );

  const edit = (change: (prev: DraftLine[]) => DraftLine[]) => {
    onEdit();
    setLines(change);
  };
  const updateQuantity = (index: number, quantity: string) =>
    edit((prev) => prev.map((line, i) => (i === index ? { ...line, quantity } : line)));
  const removeLine = (index: number) => edit((prev) => prev.filter((_, i) => i !== index));

  const handleSave = () => {
    if (!allValid) return;
    setRefusalKey(null);
    onEdit();
    saveRecipe.mutate(
      {
        baseVersion: recipe.version ?? 0,
        lines: lines.map((line, i) => ({
          ingredientProductId: line.ingredientProductId,
          quantity: quantities[i]?.value ?? 0,
        })),
      },
      {
        onSuccess: () =>
          toast.success(
            t(lines.length === 0 ? 'erp.products.recipe.removed' : 'erp.products.recipe.saved')
          ),
        onError: (error) => {
          const key = recipeSaveErrorKey(error);
          if (key === CONFLICT_KEY) onConflict();
          else setRefusalKey(key);
        },
      }
    );
  };

  return (
    <div className="space-y-3">
      {errorKey && (
        <p role="alert" className="text-xs" style={{ color: 'var(--erp-danger)' }}>
          {t(errorKey)}
        </p>
      )}
      {lines.length === 0 ? (
        <p className="text-xs py-2" style={{ color: 'var(--hub-text-dim)' }}>
          {t('erp.products.recipe.empty')}
        </p>
      ) : (
        <ul className="space-y-2">
          {lines.map((line, index) => {
            const name = line.name || t('erp.products.recipe.deletedIngredient');
            const problem = quantities[index]?.problem;
            return (
              <li
                key={line.ingredientProductId}
                className="flex flex-wrap items-center gap-2"
                data-testid="recipe-line"
              >
                <div className="min-w-0 flex-1 basis-full sm:basis-0">
                  <p className="text-sm truncate" style={{ color: 'var(--hub-text)' }}>
                    {name}
                  </p>
                  {!line.tracksInventory && (
                    <p className="text-[11px]" style={{ color: 'var(--hub-text-dim)' }}>
                      {t('erp.products.recipe.notTracked')}
                    </p>
                  )}
                </div>
                {canEdit ? (
                  <NumberField
                    dir="ltr"
                    className="sm:self-end"
                    value={line.quantity}
                    onChange={(text) => updateQuantity(index, text)}
                    aria-label={t('erp.products.recipe.quantityOf', { name })}
                    aria-invalid={false}
                    error={problem}
                    style={{
                      ...fieldStyle,
                      width: '7rem',
                      borderColor: problem ? 'var(--erp-danger)' : 'var(--hub-border)',
                    }}
                  />
                ) : (
                  <span
                    className="text-sm tabular-nums"
                    dir="ltr"
                    style={{ color: 'var(--hub-text)' }}
                  >
                    {line.quantity}
                  </span>
                )}
                <span className="text-xs w-12" style={{ color: 'var(--hub-text-muted)' }}>
                  {line.unit}
                </span>
                {canEdit && (
                  <button
                    type="button"
                    onClick={() => removeLine(index)}
                    aria-label={t('erp.products.recipe.remove', { name })}
                    className="flex items-center justify-center rounded-lg"
                    style={{ width: '44px', height: '44px', color: 'var(--hub-text-muted)' }}
                  >
                    <X size={16} aria-hidden="true" />
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {canEdit && (
        <>
          <AddIngredient
            productId={productId}
            taken={lines.map((line) => line.ingredientProductId)}
            onAdd={(line) => edit((prev) => [...prev, line])}
          />
          {dirty && (
            <div className="flex flex-wrap gap-2 justify-end">
              <button
                type="button"
                onClick={() => {
                  setLines(saved);
                  setRefusalKey(null);
                  onEdit();
                }}
                className="px-4 rounded-lg text-sm"
                style={{
                  minHeight: '44px',
                  border: '1px solid var(--hub-border)',
                  color: 'var(--hub-text-muted)',
                }}
              >
                {t('erp.products.recipe.discard')}
              </button>
              <button
                type="button"
                onClick={handleSave}
                disabled={!allValid || saveRecipe.isPending}
                className="px-4 rounded-lg text-sm font-medium"
                style={{
                  minHeight: '44px',
                  background: ACCENT,
                  color: 'var(--erp-accent-foreground)',
                  opacity: !allValid || saveRecipe.isPending ? 0.6 : 1,
                }}
              >
                {saveRecipe.isPending
                  ? t('erp.products.recipe.saving')
                  : t('erp.products.recipe.save')}
              </button>
            </div>
          )}
        </>
      )}
    </div>
  );
};

interface AddIngredientProps {
  productId: string;
  taken: string[];
  onAdd: (line: DraftLine) => void;
}

const AddIngredient: React.FC<AddIngredientProps> = ({ productId, taken, onAdd }) => {
  const { t } = useTranslation();
  const [search, setSearch] = useState('');
  const [selectedId, setSelectedId] = useState('');
  const [quantity, setQuantity] = useState('');
  const { data, isLoading, isError } = useProducts({
    search,
    page: 1,
    pageSize: SEARCH_PAGE_SIZE,
  });
  const options = (data?.products ?? []).filter(
    (product: Product) => product.id && product.id !== productId && !taken.includes(product.id)
  );
  const selected = options.find((product) => product.id === selectedId);
  const readQuantity = useRecipeQuantity();
  const { problem } = readQuantity(quantity);
  const shownProblem = quantity.trim() === '' ? undefined : problem;

  const handleAdd = () => {
    if (!selected?.id || problem) return;
    onAdd({
      ingredientProductId: selected.id,
      name: selected.name ?? '',
      unit: selected.unit ?? '',
      tracksInventory: selected.trackInventory ?? false,
      quantity: quantity.trim(),
    });
    setSelectedId('');
    setQuantity('');
  };

  return (
    <div
      className="rounded-lg p-3 space-y-2"
      style={{ background: 'var(--hub-hover)', border: '1px dashed var(--hub-border)' }}
    >
      <input
        type="search"
        value={search}
        onChange={(e) => {
          setSearch(e.target.value);
          setSelectedId('');
        }}
        placeholder={t('erp.products.recipe.search')}
        aria-label={t('erp.products.recipe.search')}
        style={{ ...fieldStyle, width: '100%' }}
      />
      <div className="flex flex-wrap gap-2">
        <select
          value={selectedId}
          onChange={(e) => setSelectedId(e.target.value)}
          aria-label={t('erp.products.recipe.ingredient')}
          disabled={isLoading || isError || options.length === 0}
          className="flex-1 basis-full sm:basis-0"
          style={{ ...fieldStyle, minWidth: 0 }}
        >
          <option value="">
            {isLoading
              ? t('erp.products.recipe.loadingProducts')
              : isError
                ? t('erp.products.recipe.productsUnavailable')
                : options.length === 0
                  ? t('erp.products.recipe.noMatches')
                  : t('erp.products.recipe.chooseIngredient')}
          </option>
          {options.map((product) => (
            <option key={product.id} value={product.id}>
              {product.name}
              {product.unit ? ` (${product.unit})` : ''}
            </option>
          ))}
        </select>
        <NumberField
          dir="ltr"
          className="sm:self-end"
          value={quantity}
          onChange={setQuantity}
          placeholder={t('erp.products.recipe.quantity')}
          aria-label={t('erp.products.recipe.quantity')}
          aria-invalid={false}
          error={shownProblem}
          style={{
            ...fieldStyle,
            width: '7rem',
            borderColor: shownProblem ? 'var(--erp-danger)' : 'var(--hub-border)',
          }}
        />
        <button
          type="button"
          onClick={handleAdd}
          disabled={!selected || problem !== undefined}
          className="flex items-center gap-1.5 px-4 rounded-lg text-sm font-medium"
          style={{
            minHeight: '44px',
            border: `1px solid ${ACCENT}`,
            color: ACCENT,
            opacity: !selected || problem !== undefined ? 0.6 : 1,
          }}
        >
          <Plus size={14} aria-hidden="true" />
          {t('erp.products.recipe.add')}
        </button>
      </div>
    </div>
  );
};

export default RecipeCard;
