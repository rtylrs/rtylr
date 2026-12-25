import { useEffect } from 'react';
import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from '@tanstack/react-query';
import { readTenantItem, removeTenantItem } from '@voxire/api';
import {
  validateUpdateFinanceSettingsRequest,
  type FinanceSettings as ApiFinanceSettings,
  type UpdateFinanceSettingsRequest,
} from '@voxire/voxie/finance/settings/v1/types';
import { z } from 'zod';
import { useUserStore } from '../../../../shared/stores/userStore';
import { financeSettingsClient as settingsClient } from '../lib/clients';
import { canFinancePermission } from '../lib/financePermissions';
import {
  FINANCE_SETTINGS_DEFAULTS,
  useSettings,
  type FinanceSettingsValues,
} from '../lib/settings';

export interface FinanceSettingsData extends FinanceSettingsValues {
  /** False until someone saves the settings for the business. */
  saved: boolean;
}

/** The settings a manager can change. Currency and tax are kept elsewhere. */
export type FinanceSettingsInput = Pick<
  FinanceSettingsValues,
  'companyName' | 'companyEmail' | 'brandColor' | 'invoicePrefix' | 'invoiceNotes'
>;

export const FINANCE_SETTINGS_FIELDS: ReadonlyArray<keyof FinanceSettingsInput> = [
  'companyName',
  'companyEmail',
  'brandColor',
  'invoicePrefix',
  'invoiceNotes',
];

export const financeSettingsKey = (businessId: string) =>
  ['finance', 'settings', businessId] as const;

function fromApi(settings: ApiFinanceSettings): FinanceSettingsData {
  const fallback = FINANCE_SETTINGS_DEFAULTS;
  return {
    companyName: settings.companyName ?? fallback.companyName,
    companyEmail: settings.billingEmail ?? fallback.companyEmail,
    brandColor: settings.brandColor || fallback.brandColor,
    invoicePrefix: settings.invoicePrefix || fallback.invoicePrefix,
    invoiceNotes: settings.invoiceNotes ?? fallback.invoiceNotes,
    currency: settings.currency || fallback.currency,
    defaultTaxRate: settings.defaultTaxRate ?? fallback.defaultTaxRate,
    saved: settings.saved ?? false,
  };
}

function toRequest(input: FinanceSettingsInput): UpdateFinanceSettingsRequest {
  return {
    companyName: input.companyName,
    billingEmail: input.companyEmail,
    brandColor: input.brandColor,
    invoicePrefix: input.invoicePrefix,
    invoiceNotes: input.invoiceNotes,
  };
}

// The same rules the contract and the server apply.
const EMAIL = /^[^@\s]+@[^@\s]+\.[^@\s]+$/;
const COLOR = /^#[0-9A-Fa-f]{6}$/;
const PREFIX = /^[A-Za-z0-9][A-Za-z0-9/_-]{0,15}$/;
const length = (value: string) => [...value].length;

/** Which fields the server would refuse, so the form can say so before saving. */
export function invalidFinanceSettingsFields(
  input: FinanceSettingsInput
): Set<keyof FinanceSettingsInput> {
  const invalid = new Set<keyof FinanceSettingsInput>();
  if (length(input.companyName) > 255) invalid.add('companyName');
  const email = input.companyEmail.trim();
  if (length(input.companyEmail) > 255 || (email !== '' && !EMAIL.test(email))) {
    invalid.add('companyEmail');
  }
  if (!COLOR.test(input.brandColor)) invalid.add('brandColor');
  if (!PREFIX.test(input.invoicePrefix)) invalid.add('invoicePrefix');
  if (length(input.invoiceNotes) > 2000) invalid.add('invoiceNotes');
  return invalid;
}

// Settings this browser kept before the server stored them, under the old key.
const LEGACY_KEY = 'rtylr-finance-settings';
const LEGACY_DEFAULTS: FinanceSettingsInput = {
  companyName: '',
  companyEmail: '',
  brandColor: '#10b981',
  invoicePrefix: 'INV',
  invoiceNotes: 'Thank you for your business!',
};
const legacySchema = z.object({
  state: z
    .object({
      companyName: z.string(),
      companyEmail: z.string(),
      brandColor: z.string(),
      invoicePrefix: z.string(),
      invoiceNotes: z.string(),
    })
    .partial(),
});

function readLegacy(): Partial<FinanceSettingsInput> | null {
  const raw = readTenantItem(LEGACY_KEY);
  if (!raw) return null;
  try {
    const parsed = legacySchema.safeParse(JSON.parse(raw));
    return parsed.success ? parsed.data.state : null;
  } catch {
    return null;
  }
}

function forgetLegacy(): void {
  removeTenantItem(LEGACY_KEY);
}

/**
 * The fields someone changed in this browser, laid over the server values. A
 * field the server would refuse keeps the server value. Null when nothing was
 * changed here.
 */
function legacyInput(server: FinanceSettingsData): FinanceSettingsInput | null {
  const legacy = readLegacy();
  if (!legacy) return null;
  const merged: FinanceSettingsInput = {
    companyName: server.companyName,
    companyEmail: server.companyEmail,
    brandColor: server.brandColor,
    invoicePrefix: server.invoicePrefix,
    invoiceNotes: server.invoiceNotes,
  };
  let changed = false;
  for (const field of FINANCE_SETTINGS_FIELDS) {
    const value = legacy[field];
    if (value === undefined || value === LEGACY_DEFAULTS[field]) continue;
    const candidate = { ...merged, [field]: value };
    if (invalidFinanceSettingsFields(candidate).has(field)) continue;
    merged[field] = value;
    changed = true;
  }
  return changed ? merged : null;
}

/**
 * Once per business, a manager's browser hands what it kept locally to the
 * server, but only while the server has nothing saved. The local copy is then
 * dropped, as it is once the server has its own.
 */
async function adoptBrowserSettings(server: FinanceSettingsData): Promise<FinanceSettingsData> {
  if (server.saved) {
    forgetLegacy();
    return server;
  }
  if (!canFinancePermission('finance:settings:manage')) return server;
  const input = legacyInput(server);
  if (!input) return server;
  try {
    const saved = fromApi(await settingsClient.updateFinanceSettings(toRequest(input)));
    forgetLegacy();
    return saved;
  } catch {
    // Keep the local copy for the next visit; the server values still apply.
    return server;
  }
}

function currentBusinessId(): string {
  const businessId = useUserStore.getState().user?.businessId;
  return businessId ? String(businessId) : '';
}

/** The settings of the signed-in business, from the server. */
export function useFinanceSettings(): UseQueryResult<FinanceSettingsData> {
  const businessId = useUserStore((state) => state.user?.businessId);
  const key = businessId ? String(businessId) : '';
  return useQuery({
    queryKey: financeSettingsKey(key),
    queryFn: async ({ signal }) => {
      const settings = fromApi(await settingsClient.getFinanceSettings({}, { signal }));
      return currentBusinessId() === key ? adoptBrowserSettings(settings) : settings;
    },
    enabled: key !== '',
    staleTime: 60_000,
  });
}

/**
 * Loads the settings and applies them to the store every Finance page reads.
 * `ready` turns true once the store holds this business's server values.
 */
export function useSyncedFinanceSettings(): UseQueryResult<FinanceSettingsData> & {
  ready: boolean;
} {
  const query = useFinanceSettings();
  const businessId = useUserStore((state) => state.user?.businessId);
  const key = businessId ? String(businessId) : '';
  const loadedFor = useSettings((state) => state.loadedFor);
  const { data } = query;
  useEffect(() => {
    if (data && key) useSettings.getState().apply(key, data);
  }, [data, key]);
  // Without a business there is nothing to load, and the defaults stand.
  return { ...query, ready: key === '' || loadedFor === key };
}

export function useSaveFinanceSettings(): UseMutationResult<
  FinanceSettingsData,
  Error,
  FinanceSettingsInput
> {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (input: FinanceSettingsInput) => {
      const request = toRequest(input);
      const errors = validateUpdateFinanceSettingsRequest(request);
      if (errors.length) throw new Error(errors[0]);
      // The business the save is for, read before the request goes out: the
      // member may switch business while it is in flight.
      const key = currentBusinessId();
      const settings = fromApi(await settingsClient.updateFinanceSettings(request));
      if (key) {
        queryClient.setQueryData(financeSettingsKey(key), settings);
        if (currentBusinessId() === key) useSettings.getState().apply(key, settings);
      }
      return settings;
    },
  });
}
