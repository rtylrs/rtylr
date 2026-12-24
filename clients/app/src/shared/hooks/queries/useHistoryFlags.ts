import {
  useMutation,
  useQuery,
  useQueryClient,
  type UseMutationResult,
  type UseQueryResult,
} from '@tanstack/react-query';
import i18next from 'i18next';
import type { RegisterFlagLimits, RegisterReviewers } from '@voxire/voxie/hub/business/v1/types';
import { businessClient } from '../../lib/clients';
import { isCurrentBusiness } from '../../utils/isCurrentBusiness';

export interface Reviewers {
  chosen: string[];
  options: { userId: string; name: string }[];
}

export interface FlagLimits {
  /** Orders one person may void in a shift, or null when never flagged. */
  voidsPerShift: number | null;
  /** How short a close may be in the base currency, or null when never flagged. */
  shortClose: string | null;
  currency: string;
  editsAfterClose: boolean;
}

function reviewersOf({ reviewerIds, options }: RegisterReviewers): Reviewers {
  if (!Array.isArray(reviewerIds) || !Array.isArray(options)) {
    throw new Error('The reviewers were missing from the answer');
  }
  return {
    chosen: reviewerIds,
    options: options.map(({ userId, name }) => ({ userId: userId ?? '', name: name ?? '' })),
  };
}

function limitsOf(answer: RegisterFlagLimits): FlagLimits {
  const { currency, editsAfterClose, voidsPerShift, shortClose } = answer;
  if (!currency || typeof editsAfterClose !== 'boolean') {
    throw new Error('The flag limits were missing from the answer');
  }
  return {
    voidsPerShift: voidsPerShift ?? null,
    shortClose: shortClose ?? null,
    currency,
    editsAfterClose,
  };
}

function useSetting<T>(
  key: string,
  businessId: string,
  read: (signal: AbortSignal) => Promise<T>
): UseQueryResult<T> {
  return useQuery({
    queryKey: [key, businessId],
    queryFn: ({ signal }) => {
      if (!isCurrentBusiness(businessId)) {
        throw new Error(i18next.t('settings.historyFlags.loadFailed'));
      }
      return read(signal);
    },
  });
}

/** Replaces a setting. A save that ends after a business switch is not shown. */
function useSetSetting<T, Input>(
  key: string,
  businessId: string,
  write: (input: Input) => Promise<T>
): UseMutationResult<T, Error, Input> {
  const queryClient = useQueryClient();
  const queryKey = [key, businessId];
  return useMutation({
    mutationFn: async (input: Input) => {
      if (!isCurrentBusiness(businessId)) {
        throw new Error(i18next.t('settings.historyFlags.saveFailed'));
      }
      return write(input);
    },
    onSuccess: async (saved) => {
      if (!isCurrentBusiness(businessId)) {
        await queryClient.invalidateQueries({ queryKey, refetchType: 'none' });
        return;
      }
      await queryClient.cancelQueries({ queryKey });
      queryClient.setQueryData(queryKey, saved);
    },
  });
}

const REVIEWERS = 'register-reviewers';
const LIMITS = 'register-flag-limits';

/** Who is told about a flagged History line, and who may be chosen. */
export const useReviewers = (businessId: string): UseQueryResult<Reviewers> =>
  useSetting(REVIEWERS, businessId, async (signal) =>
    reviewersOf(await businessClient.getRegisterReviewers({}, { signal }))
  );

export const useSetReviewers = (
  businessId: string
): UseMutationResult<Reviewers, Error, string[]> =>
  useSetSetting(REVIEWERS, businessId, async (reviewerIds: string[]) =>
    reviewersOf(await businessClient.setRegisterReviewers({ reviewerIds }))
  );

/** The limits a History line must go above to be flagged. */
export const useFlagLimits = (businessId: string): UseQueryResult<FlagLimits> =>
  useSetting(LIMITS, businessId, async (signal) =>
    limitsOf(await businessClient.getRegisterFlagLimits({}, { signal }))
  );

export const useSetFlagLimits = (
  businessId: string
): UseMutationResult<FlagLimits, Error, FlagLimits> =>
  useSetSetting(LIMITS, businessId, async (limits: FlagLimits) =>
    limitsOf(
      await businessClient.setRegisterFlagLimits({
        ...limits,
        voidsPerShift: limits.voidsPerShift ?? undefined,
        shortClose: limits.shortClose ?? undefined,
      })
    )
  );
