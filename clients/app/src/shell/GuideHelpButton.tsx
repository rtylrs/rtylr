import type { JSX } from 'react';
import { useGuide } from '@voxire/guide';
import { CircleHelp } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useGuideReveal } from './PortalGuide';

/** Shows every marker on the page, including dismissed ones, until the page changes. */
export function GuideHelpButton(): JSX.Element | null {
  const { t } = useTranslation();
  const guide = useGuide();
  const reveal = useGuideReveal();
  if (!guide?.enabled || !reveal) return null;
  const label = t(reveal.revealAll ? 'guide.help.hide' : 'guide.help.show');

  return (
    <button
      type="button"
      // The margins keep it beside the other header buttons; the overlay
      // widens the 36px button to a 44px touch target. Literal pixels, because a
      // density control can shrink the spacing token.
      className="portal-icon-button ms-auto -me-2 after:absolute after:-inset-[4px] after:content-['']"
      onClick={reveal.toggle}
      aria-label={label}
      title={label}
    >
      <CircleHelp size={18} />
    </button>
  );
}
