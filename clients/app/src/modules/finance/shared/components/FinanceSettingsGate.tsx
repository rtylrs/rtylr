import React from 'react';
import { useTranslation } from 'react-i18next';
import { Spinner } from '@voxire/ui';
import { useSyncedFinanceSettings } from '../hooks/useFinanceSettings';
import { FinanceSettingsReadyContext } from '../lib/financeSettingsReady';
import LoadError from './LoadError';

/**
 * Holds Finance pages back until the business's settings are in, so a page
 * never starts with another currency or invoice defaults. When they cannot load
 * the pages still open for reading, under the error and its retry, but screens
 * that create records keep their save buttons off: saving on the defaults would
 * put an invoice, bill, quote or expense in the wrong currency or with no tax.
 * Once a retry succeeds the pages open again from scratch, so no form keeps a
 * default it read while the settings were missing.
 */
const FinanceSettingsGate: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const { t } = useTranslation('financeCommon');
  const { ready, isError, isFetching, refetch } = useSyncedFinanceSettings();

  if (ready) {
    return (
      <FinanceSettingsReadyContext.Provider key="ready" value={true}>
        {children}
      </FinanceSettingsReadyContext.Provider>
    );
  }
  if (!isError) {
    return (
      <div className="flex min-h-48 items-center justify-center">
        <Spinner />
      </div>
    );
  }
  return (
    <>
      <div className="px-4 pt-4 md:px-6">
        <LoadError
          title={t('financeSettings.gate.title')}
          message={t('financeSettings.gate.message')}
          onRetry={() => void refetch()}
          retrying={isFetching}
        />
      </div>
      <FinanceSettingsReadyContext.Provider key="unready" value={false}>
        {children}
      </FinanceSettingsReadyContext.Provider>
    </>
  );
};

export default FinanceSettingsGate;
