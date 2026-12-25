import Link from 'next/link';
import type { DocLanguage } from '../lib/languages';
import { strings } from '../lib/strings';
import { getSidebarGroups } from './navigation-data';

type DocsSidebarProps = {
  language: DocLanguage;
  currentRoute: string;
};

export function DocsSidebar({ language, currentRoute }: DocsSidebarProps) {
  return (
    <aside className="docs-sidebar" aria-label={strings(language).sidebarLabel}>
      {getSidebarGroups(language).map((group) => (
        <section key={group.label}>
          <h2>{group.label}</h2>
          <ul>
            {group.items.map(({ label, href, lang }) => (
              <li key={href}>
                <Link className={href === currentRoute ? 'is-active' : ''} href={href} lang={lang}>
                  {label}
                </Link>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </aside>
  );
}
