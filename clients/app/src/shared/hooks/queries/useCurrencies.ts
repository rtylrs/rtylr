import {
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
  type UseInfiniteQueryResult,
  type InfiniteData,
  type UseMutationResult,
  type UseQueryResult,
} from '@tanstack/react-query';
import { getOneKitErrorMessage } from '@voxire/api';
import i18next from 'i18next';
import { toast } from 'sonner';
import type {
  AcceptedCurrency,
  ExchangeRate,
  ListExchangeRateChangesResponse,
  ListExchangeRatesResponse,
  SupportedCurrency,
} from '@voxire/voxie/hub/currency/v1/types';
import { currencyClient } from '../../lib/clients';

const CURRENCIES_KEY = ['currencies'] as const;
const RATES_KEY = ['exchange-rates'] as const;
const SUPPORTED_KEY = ['supported-currencies'] as const;
const CHANGES_PAGE_SIZE = 20;

/** Every currency the API lets a business accept. The list is fixed, so it is fetched once. */
export const useSupportedCurrencies = (): UseQueryResult<SupportedCurrency[]> =>
  useQuery({
    queryKey: SUPPORTED_KEY,
    queryFn: async (): Promise<SupportedCurrency[]> =>
      (await currencyClient.listSupportedCurrencies({})).currencies,
    staleTime: Infinity,
  });

/** The base currency first, then every other currency the business accepts. */
export const useAcceptedCurrencies = (): UseQueryResult<AcceptedCurrency[]> =>
  useQuery({
    queryKey: CURRENCIES_KEY,
    queryFn: async (): Promise<AcceptedCurrency[]> =>
      (await currencyClient.listCurrencies({})).currencies,
  });

/** The rate in use for each accepted currency besides the base. */
export const useExchangeRates = (): UseQueryResult<ListExchangeRatesResponse> =>
  useQuery({
    queryKey: RATES_KEY,
    queryFn: async (): Promise<ListExchangeRatesResponse> => currencyClient.listExchangeRates({}),
  });

/** A currency's rate changes, newest first, a page at a time. */
export const useExchangeRateChanges = (
  code: string | null
): UseInfiniteQueryResult<InfiniteData<ListExchangeRateChangesResponse>> =>
  useInfiniteQuery({
    queryKey: [...RATES_KEY, 'changes', code],
    enabled: code !== null,
    initialPageParam: undefined as string | undefined,
    queryFn: async ({ pageParam }): Promise<ListExchangeRateChangesResponse> =>
      currencyClient.listExchangeRateChanges({
        code: code ?? '',
        pageSize: CHANGES_PAGE_SIZE,
        beforeId: pageParam,
      }),
    getNextPageParam: (last): string | undefined => last.nextBeforeId || undefined,
  });

const refresh = (queryClient: ReturnType<typeof useQueryClient>): void => {
  void queryClient.invalidateQueries({ queryKey: CURRENCIES_KEY });
  void queryClient.invalidateQueries({ queryKey: RATES_KEY });
};

const failed =
  (fallbackKey: string) =>
  (error: unknown): void => {
    toast.error(getOneKitErrorMessage(error, i18next.t(fallbackKey)));
  };

export const useAddCurrency = (): UseMutationResult<AcceptedCurrency, unknown, string> => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (code: string): Promise<AcceptedCurrency> =>
      (await currencyClient.addCurrency({ code })).currency,
    onSuccess: (currency): void => {
      refresh(queryClient);
      toast.success(i18next.t('settings.currencies.added', { code: currency.code }));
    },
    onError: failed('settings.currencies.addFailed'),
  });
};

export const useRemoveCurrency = (): UseMutationResult<unknown, unknown, string> => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (code: string): Promise<unknown> => currencyClient.removeCurrency({ code }),
    onSuccess: (_result, code): void => {
      refresh(queryClient);
      toast.success(i18next.t('settings.currencies.removed', { code }));
    },
    onError: failed('settings.currencies.removeFailed'),
  });
};

export const useSetExchangeRate = (): UseMutationResult<
  ExchangeRate,
  unknown,
  { code: string; rate: string }
> => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ code, rate }): Promise<ExchangeRate> =>
      (await currencyClient.setExchangeRate({ code, rate })).rate,
    onSuccess: (rate): void => {
      refresh(queryClient);
      toast.success(i18next.t('settings.currencies.rateSaved', { code: rate.code }));
    },
    onError: failed('settings.currencies.rateFailed'),
  });
};

export const useClearExchangeRate = (): UseMutationResult<ExchangeRate, unknown, string> => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (code: string): Promise<ExchangeRate> =>
      (await currencyClient.clearExchangeRate({ code })).rate,
    onSuccess: (rate): void => {
      refresh(queryClient);
      toast.success(i18next.t('settings.currencies.overrideCleared', { code: rate.code }));
    },
    onError: failed('settings.currencies.rateFailed'),
  });
};
