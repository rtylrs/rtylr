import React from 'react';
import { GuideMarker, useTopicAvailable, type GuideTopicId } from '@voxire/guide';
import { cn } from '../../lib/utils';

export interface LabelProps extends React.LabelHTMLAttributes<HTMLLabelElement> {
  /** Adds a guide marker beside the label. */
  guide?: GuideTopicId;
}

const Label = React.forwardRef<HTMLLabelElement, LabelProps>(
  ({ className, guide, ...props }, ref) => {
    const available = useTopicAvailable(guide);
    const label = (
      <label
        ref={ref}
        className={cn(
          'mb-1.5 block text-sm font-medium leading-none',
          className,
          available && 'mb-0'
        )}
        style={{ color: 'var(--dash-text)' }}
        {...props}
      />
    );
    if (!guide || !available) return label;

    // Outside the label, so pressing the marker does not focus the field. The
    // bottom margin keeps the marker's 44px touch area off the field below.
    return (
      <div className="mb-3.5 flex items-center gap-2">
        {label}
        <GuideMarker topic={guide} />
      </div>
    );
  }
);

Label.displayName = 'Label';

export { Label };
