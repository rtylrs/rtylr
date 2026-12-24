import React, { useEffect, useRef } from 'react';
import { Printer } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import RegisterSlip, { type RegisterSlipData } from './RegisterSlip';
import { printRegisterSlip } from './printSlip';

interface RegisterSlipSheetProps {
  slip: RegisterSlipData;
  locationId: number;
  onClose: () => void;
}

/** Shows an entry's slip as it will print, with the button that prints it. */
const RegisterSlipSheet: React.FC<RegisterSlipSheetProps> = ({ slip, locationId, onClose }) => {
  const { t, i18n } = useTranslation();
  const printRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    printRef.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/60 p-3 backdrop-blur-sm sm:items-center"
      role="dialog"
      aria-modal="true"
      aria-labelledby="register-slip-sheet-title"
    >
      <div className="flex max-h-full w-full max-w-md flex-col gap-4 rounded-2xl border border-pos-border bg-pos-card p-4">
        <h2 id="register-slip-sheet-title" className="shrink-0 text-lg font-bold text-pos-text">
          {t('register.slip.title')}
        </h2>
        <div className="min-h-0 overflow-y-auto overscroll-contain rounded-lg">
          <RegisterSlip slip={slip} />
        </div>
        <div className="grid shrink-0 grid-cols-2 gap-2">
          <button
            type="button"
            onClick={onClose}
            className="h-12 rounded-lg bg-white/10 font-semibold text-pos-text transition hover:bg-white/20"
          >
            {t('register.slip.close')}
          </button>
          <button
            ref={printRef}
            type="button"
            onClick={() => {
              try {
                printRegisterSlip(slip, locationId, i18n);
              } catch {
                toast.error(t('register.slip.printFailed'));
              }
            }}
            className="inline-flex h-12 items-center justify-center gap-2 rounded-lg bg-pos-text font-bold text-pos-bg transition hover:opacity-90"
          >
            <Printer className="h-4 w-4" aria-hidden="true" />
            {t('register.slip.print')}
          </button>
        </div>
      </div>
    </div>
  );
};

export default RegisterSlipSheet;
