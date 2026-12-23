import React from 'react';
import { useTranslation } from 'react-i18next';
import { Spinner } from '@voxire/ui';
import { useSyncedFinanceSettings } from '../hooks/useFinanceSettings';
import LoadError from './LoadError';

/**
 * Holds Finance pages back until the business's settings are in, so a page
 * never starts with another currency or invoice defaults. When they cannot load
 * the pages still open, under an error that says why amounts may look wrong.
 */
const FinanceSettingsGate: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const { t } = useTranslation('financeCommon');
  const { ready, isError, isFetching, refetch } = useSyncedFinanceSettings();

  if (ready) return <>{children}</>;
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
      {children}
    </>
  );
};

export default FinanceSettingsGate;
