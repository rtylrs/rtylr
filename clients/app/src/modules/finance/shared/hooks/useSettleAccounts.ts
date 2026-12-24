import { createOneKitClient } from '@voxire/api';
import { useQuery } from '@tanstack/react-query';
import { AccountServiceClient } from '@voxire/voxie/finance/account/v1/client';
import type { Account } from '@voxire/voxie/finance/account/v1/types';

const accountClient = createOneKitClient(AccountServiceClient, 'finance');
const PAGE_SIZE = 200;

export interface SettleAccount {
  id: string;
  name: string;
}

/**
 * Cash (1000), which is the default, and the accounts the Register keeps
 * itself: currency exchange and recovery, then each drawer and safe.
 */
const NOT_OFFERED = /^(1000|1090|1210|1050-.*|1060-.*)$/;

async function listAllAccounts(): Promise<Account[]> {
  const all: Account[] = [];
  for (let page = 1; ; page += 1) {
    const res = await accountClient.listAccounts({ page, pageSize: PAGE_SIZE });
    all.push(...(res.accounts ?? []));
    if (!res.hasMore) return all;
  }
}

/** The accounts, beside Cash, that the money of a rejected expense can go to. */
export function useSettleAccounts(currency: string, enabled: boolean) {
  return useQuery({
    queryKey: ['finance', 'chart-of-accounts', 'settle', currency],
    queryFn: async (): Promise<SettleAccount[]> =>
      (await listAllAccounts())
        .filter(
          (account) =>
            account.type === 'asset' &&
            account.isActive &&
            (account.currency || 'USD') === currency &&
            !NOT_OFFERED.test(account.code ?? '')
        )
        .map(({ id, code, name }) => ({
          id: id ?? '',
          name: [code, name].filter(Boolean).join(' '),
        })),
    enabled,
  });
}
