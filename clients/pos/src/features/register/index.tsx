import { useCloseIdentity } from '../close-session/useCloseIdentity';
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { LucideIcon } from 'lucide-react';
import {
  ArrowDownToLine,
  ArrowLeftRight,
  ArrowUpFromLine,
  Banknote,
  ConciergeBell,
  HandCoins,
  Printer,
  ReceiptText,
  Trash2,
  Truck,
  Undo2,
  Utensils,
  Vault,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import ScreenLayout from '../../layouts/ScreenLayout';
import { useCashDrawerStore, type CashMovement } from '../../shared/stores/cashDrawerStore';
import { useCashMovementQueueStore } from '../../shared/stores/cashMovementQueueStore';
import { stillCounts, undoState } from '../../shared/stores/undoneEntries';
import { useTillCurrencyStore } from '../../shared/stores/tillCurrencyStore';
import { useEmployeeSessionStore } from '../../shared/stores/employeeSessionStore';
import { useExpenseCategoryStore } from '../../shared/stores/expenseCategoryStore';
import { useStockPickStore } from '../../shared/stores/stockPickStore';
import { useRegisterSupplierStore } from '../../shared/stores/registerSupplierStore';
import { useRegisterProductStore } from '../../shared/stores/registerProductStore';
import { useRegisterSlipStore } from '../../shared/stores/registerSlipStore';
import { useBusinessName } from '../../shared/hooks/useBusinessName';
import { useReasonList } from '../../shared/services/reasons/useReasonList';
import { useTerminalContextStore } from '../../shared/stores/terminalContextStore';
import { formatCurrency, formatDate } from '../../shared/utils/format';
import { fetchSessionCash } from '../close-session/sessionCash';
import CurrencySwapForm from '../cash-drop/CurrencySwapForm';
import RegisterEntryForm from './RegisterEntryForm';
import StockUseForm from './stock-use/StockUseForm';
import { useRegisterTypeSelection } from './useRegisterTypeSelection';
import type { RegisterSlipData } from './slip/RegisterSlip';
import RegisterSlipSheet from './slip/RegisterSlipSheet';
import { slipFromMovement, slipToastId } from './slip/printSlip';
import { toast } from 'sonner';
import { refreshSlipPlace } from './slip/slipPlace';
import RegisterReview from './review/RegisterReview';
import RegisterViewSwitch, {
  registerPanelId,
  registerTabId,
  type RegisterView,
} from './review/RegisterViewSwitch';
import { useRegisterReviews } from './review/useRegisterReviews';
import UndoEntryDialog from './undo/UndoEntryDialog';
import UndoMark from './undo/UndoMark';
import { canUndo } from './undo/undoWorkflow';
import {
  REGISTER_GROUPS,
  availableRegisterTypes,
  type RegisterGroup,
  type RegisterTypeId,
} from './registerTypes';

const TYPE_ICON: Record<RegisterTypeId, LucideIcon> = {
  supplier_payment: Truck,
  expense: ReceiptText,
  paid_out: ArrowUpFromLine,
  cash_in: ArrowDownToLine,
  drop: Vault,
  top_up: HandCoins,
  swap: ArrowLeftRight,
  float: Banknote,
  waste: Trash2,
  staff_meal: Utensils,
  used_in_service: ConciergeBell,
};

const TYPE_LABEL: Record<RegisterTypeId, string> = {
  supplier_payment: 'register.types.supplierPayment',
  expense: 'register.types.expense',
  paid_out: 'register.types.paidOut',
  cash_in: 'register.types.cashIn',
  drop: 'register.types.drop',
  top_up: 'register.types.topUp',
  swap: 'register.types.swap',
  float: 'register.types.float',
  waste: 'register.types.waste',
  staff_meal: 'register.types.staffMeal',
  used_in_service: 'register.types.usedInService',
};

const TYPE_HINT: Record<RegisterTypeId, string> = {
  supplier_payment: 'register.hints.supplierPayment',
  expense: 'register.hints.expense',
  paid_out: 'register.hints.paidOut',
  cash_in: 'register.hints.cashIn',
  drop: 'register.hints.drop',
  top_up: 'register.hints.topUp',
  swap: 'register.hints.swap',
  float: 'register.hints.float',
  waste: 'register.hints.waste',
  staff_meal: 'register.hints.staffMeal',
  used_in_service: 'register.hints.usedInService',
};

const GROUP_TITLE: Record<RegisterGroup, string> = {
  out: 'register.groups.out',
  in: 'register.groups.in',
  drawer: 'register.groups.drawer',
  stock: 'register.groups.stock',
};

const MOVEMENT_LABEL: Record<CashMovement['type'], string> = {
  float: 'register.movements.float',
  drop: 'register.movements.drop',
  paid_out: 'register.movements.paidOut',
  paid_in: 'register.movements.paidIn',
  sale: 'register.movements.sale',
  change: 'register.movements.change',
  refund: 'register.movements.refund',
  swap_out: 'register.movements.swapOut',
  swap_in: 'register.movements.swapIn',
};

const RegisterScreen: React.FC = () => <RegisterForDrawer key={useCloseIdentity()} />;

const RegisterForDrawer: React.FC = () => {
  const { t, i18n } = useTranslation();
  const movements = useCashDrawerStore((s) => s.movements);
  const cashReadable = useCashDrawerStore((s) => s.cashReadable);
  const openingFloat = useCashDrawerStore((s) => s.openingFloat);
  const expectedCashFn = useCashDrawerStore((s) => s.expectedCash);
  const queue = useCashMovementQueueStore((s) => s.queue);
  // An undo that waits, or is refused, changes the figure from the queue.
  const expectedCash = useMemo(() => expectedCashFn(), [expectedCashFn, movements, openingFloat, queue]);
  const currencies = useTillCurrencyStore((s) => s.currencies);
  const refreshCurrencies = useTillCurrencyStore((s) => s.refresh);
  const locationId = useTerminalContextStore((s) => s.locationId);
  const operatorToken = useEmployeeSessionStore((s) => s.employee?.operatorToken ?? null);
  const employeeId = useEmployeeSessionStore((s) => Number(s.employee?.id) || null);
  const refreshCategories = useExpenseCategoryStore((s) => s.refresh);
  const refreshStockPicks = useStockPickStore((s) => s.refresh);
  const refreshSuppliers = useRegisterSupplierStore((s) => s.refresh);
  const refreshProducts = useRegisterProductStore((s) => s.refresh);
  // Read when the screen opens, so a till that goes offline later still offers it.
  // A server that gives the cash list also takes notes.
  const takesNotes = useReasonList('cash').list !== undefined;
  // The same for the reasons an undo asks for.
  useReasonList('correction');
  const storedDrawerCurrency = useTillCurrencyStore((s) => s.drawerCurrency);
  const drawerCurrency = storedDrawerCurrency ?? currencies[0]?.code ?? null;
  const typeSelection = useRegisterTypeSelection();
  const types =
    typeSelection.loading || typeSelection.failed
      ? []
      : availableRegisterTypes(currencies.length, typeSelection.enabled);
  const [selected, setSelected] = useState<RegisterTypeId | null>(null);
  const current = types.find((type) => type.id === selected) ?? null;
  const offersWaste = types.some((type) => type.id === 'waste');
  const offersMeals = types.some((type) => type.id === 'staff_meal');
  const offersStock = types.some((type) => type.group === 'stock');
  useReasonList('waste', offersWaste);
  useReasonList('staff_meal', offersMeals);
  const formRef = useRef<HTMLElement>(null);
  const businessName = useBusinessName();
  const locationName = useRegisterSlipStore((s) => (locationId ? s.places[locationId] : undefined));
  const [slip, setSlip] = useState<RegisterSlipData | null>(null);
  const closeSlip = useCallback(() => setSlip(null), []);
  const [undoing, setUndoing] = useState<{ movement: CashMovement; type: string; amount: string } | null>(null);
  const closeUndo = useCallback(() => setUndoing(null), []);
  const reviews = useRegisterReviews();
  const [view, setView] = useState<RegisterView>('record');
  const reviewing = reviews.allowed && view === 'review';
  const openView = (next: RegisterView) => {
    setView(next);
    // What waits changes on other tills and in Finance, and a photo's link expires.
    if (next === 'review' && reviews.online) void reviews.reload();
  };
  const mounted = useRef(true);
  const offered = useRef(new Set<string>());
  useEffect(() => {
    mounted.current = true;
    const shown = offered.current;
    return () => {
      // The messages outlive this screen: close the ones offering its slip.
      mounted.current = false;
      shown.forEach((id) => toast.dismiss(slipToastId(id)));
      shown.clear();
    };
  }, []);
  // The entry just recorded is already in the store when this is asked. The
  // slip is built again at the click, from the stores as they are then, so a
  // location name that loads after the save is on it.
  const slipFor = useCallback(
    (clientEntryId: string) => {
      const build = () => {
        const movement = useCashDrawerStore
          .getState()
          .movements.find((m) => m.entry?.clientEntryId === clientEntryId);
        const place = locationId ? useRegisterSlipStore.getState().places[locationId] : undefined;
        return movement && stillCounts(movement, useCashMovementQueueStore.getState().queue)
          ? slipFromMovement(movement, { businessName, locationName: place, drawerCurrency })
          : null;
      };
      if (!build()) return null;
      offered.current.add(clientEntryId);
      return () => {
        offered.current.delete(clientEntryId);
        const entrySlip = build();
        if (mounted.current && entrySlip) setSlip(entrySlip);
      };
    },
    [businessName, drawerCurrency, locationId],
  );
  useEffect(() => {
    // An undone entry has no slip, so its message goes with it.
    for (const { entry, undoKey } of movements) {
      const id = entry?.clientEntryId;
      if (id && undoKey && offered.current.delete(id)) toast.dismiss(slipToastId(id));
    }
  }, [movements]);

  useEffect(() => {
    // On a phone the form opens below the picker; bring it into view.
    if (selected) formRef.current?.scrollIntoView?.({ block: 'start', behavior: 'smooth' });
  }, [selected]);

  useEffect(() => {
    // Offline the last currencies and rates stay, so an entry made now keeps
    // the rate the till had. Reading the session's cash remembers its currency.
    refreshCurrencies().catch(() => undefined);
    fetchSessionCash().catch(() => undefined);
  }, [refreshCurrencies]);

  useEffect(() => {
    // Read when the screen opens, not the form, so an expense or a supplier
    // paid offline later still has the lists. Who may read them is the PIN employee.
    if (!locationId) return;
    refreshCategories(locationId).catch(() => undefined);
    refreshSuppliers(locationId).catch(() => undefined);
    refreshProducts(locationId).catch(() => undefined);
  }, [refreshCategories, refreshSuppliers, refreshProducts, locationId, operatorToken]);

  useEffect(() => {
    // Read with the screen too, so stock can still be picked after the till goes offline.
    if (offersStock && locationId) void refreshStockPicks(locationId);
  }, [refreshStockPicks, offersStock, locationId, operatorToken]);

  useEffect(() => {
    // Kept for slips printed offline later.
    if (locationId) refreshSlipPlace(locationId).catch(() => undefined);
  }, [locationId]);

  const money = (value: number) =>
    drawerCurrency ? formatCurrency(value, drawerCurrency) : formatCurrency(value);

  return (
    <ScreenLayout title={t('register.title')}>
      {reviews.allowed && (
        <div className="max-w-4xl space-y-4 px-4 pt-4 md:px-5 md:pt-5">
          <RegisterViewSwitch value={view} waiting={reviews.waiting} onChange={openView} />
          {reviewing && (
            <div role="tabpanel" id={registerPanelId('review')} aria-labelledby={registerTabId('review')}>
              <RegisterReview reviews={reviews} />
            </div>
          )}
        </div>
      )}
      {/* Kept while the manager reviews, so a half typed entry is still there after. */}
      <div
        className="p-4 md:p-5 max-w-4xl space-y-5"
        hidden={reviewing}
        {...(reviews.allowed && {
          role: 'tabpanel',
          id: registerPanelId('record'),
          'aria-labelledby': registerTabId('record'),
        })}
      >
        {cashReadable && openingFloat != null && expectedCash != null && (
          <div className="grid grid-cols-2 gap-3">
            <div className="p-4 rounded-xl bg-pos-card border border-pos-border">
              <div className="text-xs text-pos-muted uppercase">{t('register.openingFloat')}</div>
              <div className="text-xl md:text-2xl font-bold text-pos-text" dir="ltr">
                {money(openingFloat)}
              </div>
            </div>
            <div className="p-4 rounded-xl bg-pos-card border border-pos-border">
              <div className="text-xs text-pos-muted uppercase">{t('register.expectedCash')}</div>
              <div className="text-xl md:text-2xl font-bold text-pos-text" dir="ltr">
                {money(expectedCash)}
              </div>
            </div>
          </div>
        )}

        {typeSelection.loading ? (
          <p role="status" className="text-sm text-pos-muted">
            {t('register.loadingTypes')}
          </p>
        ) : typeSelection.failed ? (
          <div role="alert" className="flex flex-wrap items-center gap-3">
            <p className="text-sm text-pos-muted">{t('register.typesFailed')}</p>
            <button
              type="button"
              onClick={typeSelection.retry}
              className="rounded-lg border border-pos-border bg-pos-card px-3 py-2 text-sm font-semibold text-pos-text hover:border-white/25"
            >
              {t('register.retryTypes')}
            </button>
          </div>
        ) : types.length === 0 ? (
          <p className="text-sm text-pos-muted">{t('register.noTypes')}</p>
        ) : null}

        <div className="space-y-4">
          {REGISTER_GROUPS.map((group) => {
            const groupTypes = types.filter((type) => type.group === group);
            if (groupTypes.length === 0) return null;
            const titleId = `register-group-${group}`;
            return (
              <section key={group} aria-labelledby={titleId} className="space-y-2">
                <h2 id={titleId} className="text-xs font-bold uppercase text-pos-muted">
                  {t(GROUP_TITLE[group])}
                </h2>
                <div className="grid grid-cols-2 md:grid-cols-3 gap-2">
                  {groupTypes.map((type) => {
                    const Icon = TYPE_ICON[type.id];
                    const active = selected === type.id;
                    return (
                      <button
                        key={type.id}
                        type="button"
                        aria-pressed={active}
                        onClick={() => setSelected(active ? null : type.id)}
                        className={`flex min-h-[4.5rem] items-start gap-3 rounded-xl border p-3 text-start transition ${
                          active
                            ? 'bg-pos-text text-pos-bg border-pos-text'
                            : 'bg-pos-card text-pos-text border-pos-border hover:border-white/25'
                        }`}
                      >
                        <Icon className="mt-0.5 h-5 w-5 shrink-0" aria-hidden="true" />
                        <span className="min-w-0">
                          <span className="block text-sm font-semibold">{t(TYPE_LABEL[type.id])}</span>
                          <span className={`block text-xs ${active ? 'opacity-80' : 'text-pos-muted'}`}>
                            {t(TYPE_HINT[type.id])}
                          </span>
                        </span>
                      </button>
                    );
                  })}
                </div>
              </section>
            );
          })}
        </div>

        {current && (
          <section
            ref={formRef}
            aria-labelledby="register-form-title"
            className="rounded-xl bg-pos-card border border-pos-border p-4 space-y-4"
          >
            <h2 id="register-form-title" className="text-base font-bold text-pos-text">
              {t(TYPE_LABEL[current.id])}
            </h2>
            {current.group === 'stock' ? (
              <StockUseForm key={current.id} kind={current.id} />
            ) : current.action ? (
              <RegisterEntryForm
                key={current.id}
                type={{ ...current, action: current.action }}
                currencies={currencies}
                drawerCurrency={drawerCurrency}
                takesNotes={takesNotes}
                slipFor={locationId ? slipFor : undefined}
              />
            ) : (
              <CurrencySwapForm currencies={currencies} drawerCurrency={drawerCurrency} />
            )}
          </section>
        )}

        {cashReadable && (
          <section aria-labelledby="register-recent-title">
            <h2 id="register-recent-title" className="text-sm font-bold text-pos-text mb-2">
              {t('register.recent')}
            </h2>
            {movements.length === 0 ? (
              <p className="text-sm text-pos-muted">{t('register.noEntries')}</p>
            ) : (
              <ul className="space-y-1.5">
                {movements.slice(0, 20).map((m) => {
                  const undone = undoState(m, queue);
                  const counts = undone === null || undone === 'refused';
                  const entrySlip = counts
                    ? slipFromMovement(m, { businessName, locationName, drawerCurrency })
                    : null;
                  const label = t(MOVEMENT_LABEL[m.type]);
                  const amount = m.currency ? formatCurrency(m.amount, m.currency) : money(m.amount);
                  return (
                    <li
                      key={m.id}
                      className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 p-3 rounded-lg bg-white/5 border border-pos-border text-sm"
                    >
                      <span className="text-pos-muted">{label}</span>
                      <span
                        className={`font-semibold ${counts ? 'text-pos-text' : 'text-pos-muted line-through'}`}
                        dir="ltr"
                      >
                        {amount}
                      </span>
                      <span className="text-pos-muted text-xs">{formatDate(m.at, i18n.language)}</span>
                      <UndoMark state={undone} />
                      {entrySlip && locationId && (
                        <button
                          type="button"
                          onClick={() => setSlip(entrySlip)}
                          aria-label={t('register.slip.printSlipFor', { what: label })}
                          className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-pos-border bg-pos-card px-3 text-xs font-semibold text-pos-text hover:border-white/25"
                        >
                          <Printer className="h-4 w-4" aria-hidden="true" />
                          {t('register.slip.printSlip')}
                        </button>
                      )}
                      {canUndo(m, employeeId, queue) && (
                        <button
                          type="button"
                          onClick={() =>
                            setUndoing({
                              movement: m,
                              type: m.swap ? t('register.types.swap') : label,
                              amount,
                            })
                          }
                          aria-label={t('register.undo.undoFor', { what: label })}
                          className="inline-flex h-9 items-center gap-1.5 rounded-lg border border-pos-border bg-pos-card px-3 text-xs font-semibold text-pos-text hover:border-white/25"
                        >
                          <Undo2 className="h-4 w-4 rtl:-scale-x-100" aria-hidden="true" />
                          {t('register.undo.undo')}
                        </button>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </section>
        )}
      </div>
      {slip && locationId && (
        <RegisterSlipSheet slip={slip} locationId={locationId} onClose={closeSlip} />
      )}
      {undoing && (
        <UndoEntryDialog {...undoing} drawerCurrency={drawerCurrency} onClose={closeUndo} />
      )}
    </ScreenLayout>
  );
};

export default RegisterScreen;
