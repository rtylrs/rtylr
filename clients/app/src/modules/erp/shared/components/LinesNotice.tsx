import React from 'react';
import { useTranslation } from 'react-i18next';
import type { DraftLines } from '../hooks/useDraftLines';

/** Says why nothing was saved, and offers 0 for costs that were left blank. */
const LinesNotice: React.FC<{
  draft: Pick<DraftLines<unknown>, 'notice' | 'asksCost' | 'fillCosts'>;
}> = ({ draft }) => {
  const { t } = useTranslation();
  if (!draft.notice && !draft.asksCost) return null;
  return (
    <div className="space-y-1 text-xs leading-5" style={{ color: 'var(--hub-text)' }}>
      {draft.notice && <p role="alert">{t(`erp.lines.${draft.notice}`)}</p>}
      {draft.asksCost && (
        <button type="button" onClick={draft.fillCosts} className="font-semibold underline">
          {t('erp.lines.useZero')}
        </button>
      )}
    </div>
  );
};

export default LinesNotice;
