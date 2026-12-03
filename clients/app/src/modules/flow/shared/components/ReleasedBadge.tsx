import React from 'react';
import { Rocket } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { FLAG_KEYS, useFeatureFlag } from '@voxire/config';
import { formatShortDate } from '../lib/utils';

/**
 * "Released in v1.4", or "Live 14 Nov" when the release is named after a
 * commit or a date (T-378). The server says which, so a short commit that
 * starts with a digit is not mistaken for a version. Nothing until released,
 * or while app.flow.releases is off.
 */
const ReleasedBadge = ({
  version,
  releasedAt,
  asVersion,
}: {
  version?: string;
  releasedAt?: string;
  asVersion?: boolean;
}): React.JSX.Element | null => {
  const { t, i18n } = useTranslation();
  const on = useFeatureFlag(FLAG_KEYS.APP_FLOW_RELEASES);
  if (!on || !version) return null;
  const label = asVersion
    ? t('flow.releases.badgeVersion', { version })
    : t('flow.releases.badgeLive', {
        date: releasedAt ? formatShortDate(releasedAt, i18n.language) : version,
      });
  return (
    <span
      className="inline-flex shrink-0 items-center gap-1 rounded-full px-1.5 py-0.5 text-flow-meta font-medium"
      style={{ background: 'var(--flow-hover)', color: 'var(--color-success)' }}
      title={t('flow.releases.badgeTitle', { version })}
    >
      <Rocket size={10} aria-hidden="true" />
      {label}
    </span>
  );
};

export default ReleasedBadge;
