import type { GuideTopicId } from '@voxire/guide';
import { GuideBeside } from '../../../../shared/components/GuideBeside';
import React from 'react';
import Breadcrumbs, { Crumb } from './Breadcrumbs';

interface PageHeaderProps {
  guide?: GuideTopicId;
  title: string;
  description?: string;
  breadcrumbs?: Crumb[];
  actions?: React.ReactNode;
}

const PageHeader: React.FC<PageHeaderProps> = ({
  guide,
  title,
  description,
  breadcrumbs,
  actions,
}) => {
  return (
    <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
      <div className="min-w-0">
        {breadcrumbs && breadcrumbs.length > 0 && (
          <div className="mb-2">
            <Breadcrumbs items={breadcrumbs} />
          </div>
        )}
        <GuideBeside guide={guide}>
          <h2 className="text-xl font-semibold" style={{ color: 'var(--hub-text)' }}>
            {title}
          </h2>
        </GuideBeside>
        {description && (
          <p className="text-sm mt-0.5" style={{ color: 'var(--hub-text-muted)' }}>
            {description}
          </p>
        )}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  );
};

export default PageHeader;
