import { quarantineLegacyUnkeyedStorage } from './legacyQuarantine';
import { setActiveLocationScope, withPersistenceSuppressed } from './posTenantStorage';
import { useUserStore } from '../../stores/userStore';
import { useTerminalContextStore } from '../../stores/terminalContextStore';
import { useSettingsStore } from '../../stores/settingsStore';
import { useGiftCardStore } from '../../stores/giftCardStore';
import { useEmployeeSessionStore } from '../../stores/employeeSessionStore';
import { useOfflineQueueStore } from '../../stores/offlineQueueStore';
import { useCashMovementQueueStore } from '../../stores/cashMovementQueueStore';
import { useTillCurrencyStore } from '../../stores/tillCurrencyStore';
import { useExpenseCategoryStore } from '../../stores/expenseCategoryStore';
import { useRegisterSupplierStore } from '../../stores/registerSupplierStore';
import { useRegisterProductStore } from '../../stores/registerProductStore';
import { useRegisterSlipStore } from '../../stores/registerSlipStore';
import { useReasonListStore } from '../../stores/reasonListStore';
import { useRegisterTypeStore } from '../../stores/registerTypeStore';
import { useSessionCloseQueueStore } from '../../stores/sessionCloseQueueStore';
import { useStockPickStore } from '../../stores/stockPickStore';
import { useStockUseQueueStore } from '../../stores/stockUseQueueStore';
import { useCartStore } from '../../stores/cartStore';
import { useHeldOrdersStore } from '../../stores/heldOrdersStore';
import { useCashDrawerStore } from '../../stores/cashDrawerStore';
import { useReceiptsStore } from '../../stores/receiptsStore';

let hydratedBusinessId: string | null = null;
let hydratedLocationKey: string | null = null;

type HydrationListener = (businessId: string | null) => void;
const hydrationListeners = new Set<HydrationListener>();

function notifyHydrationListeners(): void {
  for (const listener of hydrationListeners) {
    try {
      listener(hydratedBusinessId);
    } catch {
      // Ignore subscriber errors.
    }
  }
}

export function getHydratedBusinessId(): string | null {
  return hydratedBusinessId;
}

export function onHydratedBusinessChange(listener: HydrationListener): () => void {
  hydrationListeners.add(listener);
  return () => {
    hydrationListeners.delete(listener);
  };
}

function resetLocationStoresInMemory(): void {
  withPersistenceSuppressed(() => {
    useCartStore.getState().clearCart();
    useHeldOrdersStore.setState({ orders: [] });
    useCashDrawerStore.setState({
      sessionId: null,
      scope: undefined,
      cashReadable: false,
      openedAt: undefined,
      openingFloat: 0,
      movements: [],
      opened: false,
    });
    useTillCurrencyStore.setState({ drawerCurrency: null });
    useReceiptsStore.setState({ receipts: [] });
  });
}

function resetBusinessStoresInMemory(): void {
  withPersistenceSuppressed(() => {
    useTerminalContextStore.setState({ businessId: null, locationId: null, terminalId: null });
    useSettingsStore.getState().reset();
    useGiftCardStore.setState({ cards: [] });
    useEmployeeSessionStore.setState({ employee: null, isActive: false, loading: false, error: null });
    useOfflineQueueStore.setState({ queue: [] });
    useCashMovementQueueStore.setState({ queue: [] });
    useTillCurrencyStore.setState({ base: null, currencies: [], fetchedAt: null });
    useExpenseCategoryStore.setState({ categories: [] });
    useRegisterSupplierStore.setState({ suppliers: [] });
    useRegisterProductStore.setState({ products: [] });
    useRegisterSlipStore.setState({ places: {}, printed: [], prints: [] });
    useReasonListStore.setState({ businessId: null, lists: {} });
    useRegisterTypeStore.setState({ businessId: null, enabled: null });
    useSessionCloseQueueStore.setState({ queue: [], receipts: [] });
    useStockUseQueueStore.setState({ queue: [], discards: [] });
    useStockPickStore.setState({ locationId: null, products: [], staff: [], loading: false, failed: false });
  });
}

/**
 * Runs the one-time legacy unkeyed quarantine and rehydrates all
 * business-scoped POS stores once the active token's business id is known.
 */
export async function hydratePosBusinessStores(businessId: string): Promise<void> {
  const normalized = businessId.trim();
  if (!normalized) return;

  quarantineLegacyUnkeyedStorage();

  if (hydratedBusinessId === normalized) return;

  if (hydratedBusinessId !== null) {
    setActiveLocationScope(null);
    hydratedLocationKey = null;
    resetLocationStoresInMemory();
    resetBusinessStoresInMemory();
  }

  await Promise.all([
    Promise.resolve(useUserStore.persist.rehydrate()),
    // Before the employee: it sets the location a stored PIN sign-in must match.
    Promise.resolve(useTerminalContextStore.persist.rehydrate()),
    Promise.resolve(useSettingsStore.persist.rehydrate()),
    Promise.resolve(useGiftCardStore.persist.rehydrate()),
    Promise.resolve(useEmployeeSessionStore.persist.rehydrate()),
    Promise.resolve(useOfflineQueueStore.persist.rehydrate()),
    Promise.resolve(useCashMovementQueueStore.persist.rehydrate()),
    Promise.resolve(useTillCurrencyStore.persist.rehydrate()),
    Promise.resolve(useExpenseCategoryStore.persist.rehydrate()),
    Promise.resolve(useRegisterSupplierStore.persist.rehydrate()),
    Promise.resolve(useRegisterProductStore.persist.rehydrate()),
    Promise.resolve(useRegisterSlipStore.persist.rehydrate()),
    Promise.resolve(useReasonListStore.persist.rehydrate()),
    Promise.resolve(useRegisterTypeStore.persist.rehydrate()),
    Promise.resolve(useSessionCloseQueueStore.persist.rehydrate()),
    Promise.resolve(useStockUseQueueStore.persist.rehydrate()),
    Promise.resolve(useStockPickStore.persist.rehydrate()),
  ]);

  const terminalLocationId = useTerminalContextStore.getState().locationId;
  setActiveLocationScope(terminalLocationId);

  hydratedBusinessId = normalized;
  notifyHydrationListeners();

  if (terminalLocationId) {
    await hydratePosLocationStores(normalized, terminalLocationId);
  }
}

/**
 * Rehydrates all location-scoped POS stores (cart, held orders, cash drawer,
 * receipts) for `(businessId, locationId)`. Clears in-memory location state
 * before switching so one location's state never bleeds into another.
 */
export async function hydratePosLocationStores(
  businessId: string,
  locationId: number | null
): Promise<void> {
  const normalizedBiz = businessId.trim();
  if (!normalizedBiz || !locationId || !Number.isFinite(locationId) || locationId <= 0) {
    setActiveLocationScope(null);
    hydratedLocationKey = null;
    resetLocationStoresInMemory();
    return;
  }

  const normalizedLoc = Math.floor(locationId);
  const nextKey = `${normalizedBiz}:${normalizedLoc}`;
  if (hydratedLocationKey === nextKey) return;

  resetLocationStoresInMemory();
  setActiveLocationScope(normalizedLoc);

  await Promise.all([
    Promise.resolve(useCartStore.persist.rehydrate()),
    Promise.resolve(useHeldOrdersStore.persist.rehydrate()),
    Promise.resolve(useCashDrawerStore.persist.rehydrate()),
    Promise.resolve(useReceiptsStore.persist.rehydrate()),
  ]);

  hydratedLocationKey = nextKey;
}

/** Test seam: clears hydration markers and active location scope. */
export function resetPosHydrationStateForTests(): void {
  hydratedBusinessId = null;
  hydratedLocationKey = null;
  setActiveLocationScope(null);
  notifyHydrationListeners();
}
