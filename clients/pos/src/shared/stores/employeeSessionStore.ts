import { create } from 'zustand';
import { persist } from 'zustand/middleware';
import { createOneKitClient } from '@voxire/api';
import { UserServiceClient } from '@voxire/voxie/pos/user/v1/client';
import { posBusinessStorage } from '../services/storage/posTenantStorage';
import { TranslatableError } from '../utils/translatableError';

const userClient = createOneKitClient(UserServiceClient, 'pos');

export interface EmployeeCapabilities {
  canVoid: boolean;
  canRefund: boolean;
  canOpenDrawer: boolean;
  canApplyDiscount: boolean;
  maxDiscountPct: number;
}

export interface Employee {
  /** Team users.id — the unified identity behind the PIN. */
  id: string;
  posUserId: string;
  locationId: number;
  name: string;
  role: string;
  capabilities: EmployeeCapabilities;
  /**
   * Signed by the server at PIN sign-in. Register entries carry it so they are
   * recorded under this employee and not the account the device is logged in
   * with. Null or absent when the server issued none, and on an employee
   * persisted by an older version of the POS.
   */
  operatorToken?: string | null;
  /** When operatorToken stops being accepted for new entries (ISO 8601). */
  operatorTokenExpiresAt?: string | null;
}

interface EmployeeSessionState {
  employee: Employee | null;
  isActive: boolean;
  loading: boolean;
  error: string | null;
  /** The translation to show for error, when it has one. */
  errorKey: string | null;
}

interface EmployeeSessionActions {
  authenticatePin: (locationId: number, userId: number, pin: string) => Promise<void>;
  endSession: () => void;
  clearError: () => void;
}

const INVALID_EMPLOYEE_ERROR = 'Employee login returned invalid employee data';
const BLANK_PIN_ERROR = 'Enter your employee PIN';
const DEVICE_NO_ACCESS_ERROR = "This device's account has no access to this location";

function isForbidden(error: unknown): boolean {
  return (
    error !== null && typeof error === 'object' && 'statusCode' in error && error.statusCode === 403
  );
}

function positiveId(value: unknown): string | null {
  const numeric = typeof value === 'string' ? Number(value.trim()) : Number(value);
  if (!Number.isFinite(numeric) || numeric <= 0) return null;
  return String(Math.floor(numeric));
}

function trimmedText(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  return trimmed || null;
}

function asBool(value: unknown): boolean {
  return value === true;
}

function asNumber(value: unknown): number {
  const n = Number(value);
  return Number.isFinite(n) ? n : 0;
}

// Backend VerifyPINResponse (camelCased by @voxire/api): user_id, pos_user_id,
// location_id, role, display_name, capability flags and the operator token.
// The PIN is never echoed. The operator token is persisted so a reload keeps
// the employee signed in; it only works from this device's account, at this
// location, and for one shift.
function normalizeVerifyResponse(raw: unknown): Employee {
  if (!raw || typeof raw !== 'object') {
    throw new Error(INVALID_EMPLOYEE_ERROR);
  }
  const r = raw as Record<string, unknown>;
  const id = positiveId(r.userId ?? r.user_id);
  const name = trimmedText(r.displayName ?? r.display_name ?? r.name);
  const role = trimmedText(r.role) ?? 'cashier';
  if (!id || !name) {
    throw new Error(INVALID_EMPLOYEE_ERROR);
  }
  return {
    id,
    posUserId: positiveId(r.posUserId ?? r.pos_user_id) ?? '0',
    locationId: asNumber(r.locationId ?? r.location_id),
    name,
    role,
    capabilities: {
      canVoid: asBool(r.canVoid ?? r.can_void),
      canRefund: asBool(r.canRefund ?? r.can_refund),
      canOpenDrawer: asBool(r.canOpenDrawer ?? r.can_open_drawer),
      canApplyDiscount: asBool(r.canApplyDiscount ?? r.can_apply_discount),
      maxDiscountPct: asNumber(r.maxDiscountPct ?? r.max_discount_pct),
    },
    operatorToken: trimmedText(r.operatorToken ?? r.operator_token),
    operatorTokenExpiresAt: trimmedText(r.operatorTokenExpiresAt ?? r.operator_token_expires_at),
  };
}

/**
 * Milliseconds until the employee's PIN sign-in stops being accepted, or null
 * when it never expires on its own (no token was issued).
 */
export function pinSignInRemainingMs(employee: Employee | null, now: number): number | null {
  const expiresAt = employee?.operatorTokenExpiresAt;
  if (!expiresAt) return null;
  const at = Date.parse(expiresAt);
  if (!Number.isFinite(at)) return 0;
  return Math.max(0, at - now);
}

export const useEmployeeSessionStore = create<EmployeeSessionState & EmployeeSessionActions>()(
  persist(
    (set) => ({
      employee: null,
      isActive: false,
      loading: false,
      error: null,
      errorKey: null,

      authenticatePin: async (locationId: number, userId: number, pin: string) => {
        const normalizedPin = pin.trim();
        if (!normalizedPin) {
          set({ loading: false, error: BLANK_PIN_ERROR, errorKey: null });
          throw new Error(BLANK_PIN_ERROR);
        }

        set({ loading: true, error: null, errorKey: null });
        try {
          const data = await userClient.verifyPOSUserPIN({
            locationId: String(locationId),
            userId: String(userId),
            pin: normalizedPin,
          });
          const employee = normalizeVerifyResponse(data);
          set({ employee, isActive: true, loading: false, error: null });
        } catch (err) {
          // A wrong PIN is a 401. A 403 is about the device's own account, so
          // trying the PIN again would never help.
          if (isForbidden(err)) {
            const refusal = new TranslatableError(DEVICE_NO_ACCESS_ERROR, 'login.pin.deviceNoAccess');
            set({
              loading: false,
              employee: null,
              isActive: false,
              error: refusal.message,
              errorKey: refusal.key,
            });
            throw refusal;
          }
          const message =
            err instanceof Error && err.message === INVALID_EMPLOYEE_ERROR
              ? err.message
              : 'Incorrect PIN';
          set({ loading: false, employee: null, isActive: false, error: message });
          throw err;
        }
      },

      endSession: () => {
        set({ employee: null, isActive: false, error: null, errorKey: null });
      },

      clearError: () => set({ error: null, errorKey: null }),
    }),
    {
      name: 'employee-session',
      storage: posBusinessStorage,
      skipHydration: true,
      partialize: (state) => ({
        employee: state.employee,
        isActive: state.isActive,
      }),
    }
  )
);
