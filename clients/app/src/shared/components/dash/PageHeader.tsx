import type { ReactNode } from 'react';
import { cn } from '../../lib/utils';

interface PageHeaderProps {
  title: ReactNode;
  /** Sits beside the heading, outside its accessible name. */
  titleAdornment?: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  className?: string;
}

export function PageHeader({
  title,
  titleAdornment,
  description,
  actions,
  className,
}: PageHeaderProps) {
  return (
    <header className={cn('portal-page-header', className)}>
      <div className="min-w-0">
        {titleAdornment ? (
          <div className="flex items-center gap-2">
            <h1>{title}</h1>
            {titleAdornment}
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
