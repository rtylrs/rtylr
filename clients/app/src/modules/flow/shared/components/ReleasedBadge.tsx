import React from 'react';
import { Rocket } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { formatShortDate } from '../lib/utils';

const VERSION_LIKE = /^v?\d/;

/**
 * "Released in v1.4", or "Live 14 Nov" when the release is named after a
 * commit or a date rather than a version (T-378). Nothing until released.
 */
const ReleasedBadge = ({
  version,
  releasedAt,
}: {
  version?: string;
  releasedAt?: string;
}): React.JSX.Element | null => {
  const { t, i18n } = useTranslation();
  if (!version) return null;
  const label = VERSION_LIKE.test(version)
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
