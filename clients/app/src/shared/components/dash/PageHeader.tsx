import { GuideMarker, useTopicAvailable, type GuideTopicId } from '@voxire/guide';
import type { ReactNode } from 'react';
import { cn } from '../../lib/utils';

interface PageHeaderProps {
  title: ReactNode;
  guide?: GuideTopicId;
  /** Sits beside the heading, outside its accessible name. */
  titleAdornment?: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  className?: string;
}

export function PageHeader({
  title,
  guide,
  titleAdornment,
  description,
  actions,
  className,
}: PageHeaderProps) {
  const available = useTopicAvailable(guide);
  return (
    <header className={cn('portal-page-header', className)}>
      <div className="min-w-0">
        {titleAdornment || available ? (
          <div className="flex items-center gap-2">
            <h1>{title}</h1>
            {titleAdornment}
            {guide && available && <GuideMarker topic={guide} />}
          </div>
        ) : (
          <h1>{title}</h1>
        )}
        {description && <p>{description}</p>}
      </div>
      {actions && <div className="portal-page-actions">{actions}</div>}
    </header>
  );
}
