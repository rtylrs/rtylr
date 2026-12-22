import { useEffect, useRef, useState } from 'react';
import { type GiftScope, verifyGift } from './giftSettlement';

interface VerifiedGift {
  revision: number;
  input: string;
  scope: GiftScope;
  code: string;
  active: boolean;
  balance: number;
}

export function useGiftVerification() {
  const [code, setCode] = useState('');
  const [checking, setChecking] = useState(false);
  const [verified, setVerified] = useState<VerifiedGift | null>(null);
  const revision = useRef(0);

  useEffect(() => () => {
    revision.current++;
  }, []);

  function edit(value: string) {
    revision.current++;
    setCode(value);
    setVerified(null);
    setChecking(false);
  }

  async function verify(expected?: GiftScope) {
    const input = code.trim();
    if (!input) return;
    const request = ++revision.current;
    setChecking(true);
    setVerified(null);
    try {
      const { card, scope } = await verifyGift(input, expected);
      if (revision.current !== request) return;
      if (!card) return null;
      const result = {
        revision: request,
        input,
        scope,
        code: card.code ?? input,
        active: Boolean(card.isActive),
        balance: card.currentBalance ?? 0,
      };
      setVerified(result);
      return result;
    } catch (error) {
      if (revision.current === request) throw error;
    } finally {
      if (revision.current === request) setChecking(false);
    }
  }

  // An edit invalidates even a lookup whose server code normalizes to the same value.
  const card = verified?.input === code.trim() ? verified : null;
  const isCurrent = () => card !== null && card.revision === revision.current;
  return { code, edit, checking, verify, card, isCurrent };
}
