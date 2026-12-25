import type { JSX } from 'react';
import { useGuide, useRegionHasMarkers } from '@voxire/guide';
import { cn } from '@voxire/ui';
import { CircleHelp } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useGuideReveal } from './PortalGuide';

/**
 * Shows every marker in the region around it, including dismissed ones, until its
 * page changes. Renders nothing where the region has no markers.
 */
export function GuideHelpButton({ className }: { className?: string }): JSX.Element | null {
  const { t } = useTranslation();
  const guide = useGuide();
  const reveal = useGuideReveal();
  const hasMarkers = useRegionHasMarkers();
  if (!guide?.enabled || !reveal || !hasMarkers) return null;
  const label = t(reveal.revealAll ? 'guide.help.hide' : 'guide.help.show');

  return (
    <button
      type="button"
      // The overlay widens the 36px button to a 44px touch target. Literal
      // pixels, because a density control can shrink the spacing token.
      className={cn(
        "portal-icon-button after:absolute after:-inset-[4px] after:content-['']",
        className
      )}
      onClick={reveal.toggle}
      aria-label={label}
      title={label}
    >
      <CircleHelp size={18} />
    </button>
  );
}
