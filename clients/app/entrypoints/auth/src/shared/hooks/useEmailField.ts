import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { isEmail } from '../lib/validation';

export interface EmailField {
  email: string;
  setEmail: (value: string) => void;
  /** A non-empty value that is not an email address yet. */
  invalid: boolean;
  /** Translated message, only once the field was left or the form submitted. */
  error: string | undefined;
  /** Start showing the error: call on blur and on submit. */
  reveal: () => void;
}

const isInvalid = (value: string): boolean => value.length > 0 && !isEmail(value);

/**
 * An email field that is judged only after the user is done with it. Judging
 * every keystroke flagged each half-typed address and pushed the next field
 * around under the user's finger (T-1171).
 */
export const useEmailField = (initial = ''): EmailField => {
  const { t } = useTranslation();
  const [email, setValue] = useState(initial);
  const [revealed, setRevealed] = useState(false);
  const invalid = isInvalid(email);

  return {
    email,
    setEmail: (value) => {
      setValue(value);
      // A shown error stays until the address is fixed, then waits for the next blur.
      if (!isInvalid(value)) setRevealed(false);
    },
    invalid,
    error: revealed && invalid ? t('auth.login.invalidEmailFormat') : undefined,
    reveal: () => setRevealed(invalid),
  };
};
