import { cn } from '@voxire/ui';
import type { ReactNode } from 'react';
import { GuideMarker, useTopicAvailable, type GuideTopicId } from '@voxire/guide';

export function GuideBeside({
  guide,
  enabled = true,
  children,
  className,
}: {
  enabled?: boolean;
  guide?: GuideTopicId;
  children: ReactNode;
  className?: string;
}) {
  const available = useTopicAvailable(guide);
  if (!enabled || !guide || !available) return <>{children}</>;
  return (
    <div className={cn('flex min-w-0 items-center gap-2', className)}>
      {children}
      <GuideMarker topic={guide} className="shrink-0" />
    </div>
  );
}
