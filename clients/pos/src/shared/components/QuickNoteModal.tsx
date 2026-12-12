import React, { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';

interface QuickNoteModalProps {
  open: boolean;
  initialValue?: string;
  title?: string;
  onSave: (value: string) => void;
  onCancel: () => void;
}

const QuickNoteModal: React.FC<QuickNoteModalProps> = ({
  open,
  initialValue = '',
  title,
  onSave,
  onCancel,
}) => {
  const { t } = useTranslation();
  const [value, setValue] = useState(initialValue);

  useEffect(() => {
    if (open) {
      setValue(initialValue);
    }
  }, [initialValue, open]);

  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm p-4"
      role="dialog"
      aria-modal="true"
    >
      <div className="w-full max-w-md rounded-2xl bg-pos-card border border-pos-border p-5 space-y-4">
        <h2 className="text-lg font-bold text-pos-text">{title ?? t('shared.quickNote.title')}</h2>
        <textarea
          rows={4}
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder={t('shared.quickNote.placeholder')}
          className="w-full px-3 py-2 rounded-lg bg-white/8 border border-pos-border text-pos-text outline-none focus:border-white/25 resize-none"
        />
        <div className="grid grid-cols-2 gap-2">
          <button
            className="h-12 rounded-lg bg-white/10 text-pos-text font-semibold"
            onClick={onCancel}
          >
            {t('common.cancel')}
          </button>
          <button
            className="h-12 rounded-lg bg-pos-text text-pos-bg font-bold"
            onClick={() => onSave(value)}
          >
            {t('common.save')}
          </button>
        </div>
      </div>
    </div>
  );
};

export default QuickNoteModal;
