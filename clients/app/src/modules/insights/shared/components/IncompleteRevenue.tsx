import React from 'react';
import { AlertTriangle } from 'lucide-react';
import { useTranslation } from 'react-i18next';

const SOURCES = ['pos', 'erp', 'finance'] as const;

interface IncompleteRevenueProps {
  /** The missing sources of each figure on the page. */
  missing: (string[] | undefined)[];
}

/** Says which sales the revenue on this page is short of. */
const IncompleteRevenue = ({ missing }: IncompleteRevenueProps): React.JSX.Element | null => {
  const { t } = useTranslation();
  const apps = new Set(missing.flatMap((sources) => sources ?? []));
  const names = SOURCES.filter((app) => apps.has(app)).map((app) =>
    t(`insights.incompleteRevenue.sources.${app}`)
  );
  if (names.length === 0) return null;

  return (
    <div
      role="status"
      className="flex items-start gap-2 rounded-xl p-4 text-sm"
      style={{
        background: 'var(--hub-card)',
        border: '1px solid var(--hub-border)',
        color: 'var(--hub-text)',
      }}
    >
      <AlertTriangle size={16} className="mt-0.5 shrink-0" style={{ color: 'var(--delta-down)' }} />
      <p>{t('insights.incompleteRevenue.message', { sources: names.join(' · ') })}</p>
    </div>
  );
};

export default IncompleteRevenue;
