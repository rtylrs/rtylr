import { useLayoutEffect, useState } from 'react';

// Canvas paint styles cannot resolve var(). Read the app scope, where Portal
// overrides the root accent, and refresh when the theme changes.
export function useChartColors() {
  const [scope, setScope] = useState<HTMLDivElement | null>(null);
  const [colors, setColors] = useState({
    accent: '',
    muted: '',
    card: '',
    text: '',
    label: '',
    border: '',
  });

  useLayoutEffect(() => {
    if (!scope) return;
    const update = () => {
      const style = getComputedStyle(scope);
      const read = (name: string) => style.getPropertyValue(name).trim();
      setColors({
        accent: read('--accent'),
        muted: read('--accent-muted'),
        card: read('--hub-card'),
        text: read('--hub-text'),
        label: read('--hub-text-muted'),
        border: read('--hub-border'),
      });
    };
    update();
    const observer = new MutationObserver(update);
    observer.observe(document.documentElement, { attributeFilter: ['data-theme', 'style'] });
    const app = scope.closest('[data-app]');
    if (app) observer.observe(app, { attributeFilter: ['style'] });
    return () => observer.disconnect();
  }, [scope]);

  return { colors, chartScope: setScope };
}
