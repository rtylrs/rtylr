import { createContext, useContext } from 'react';

/**
 * False while Finance pages are open but the business's settings could not
 * load. Pages can still be read, but anything that creates a record from the
 * settings (base currency, default tax, invoice notes) must not save, or it
 * would save the browser defaults instead of the business's own.
 */
export const FinanceSettingsReadyContext = createContext(true);

/** Whether a Finance screen may create records from the business settings. */
export function useFinanceSettingsReady(): boolean {
  return useContext(FinanceSettingsReadyContext);
}
