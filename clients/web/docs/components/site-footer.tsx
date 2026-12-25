import Link from 'next/link';
import type { DocLanguage } from '../lib/languages';
import { strings } from '../lib/strings';
import { LanguageLinks } from './language-switcher';
import { getFooterGroups } from './navigation-data';

export function SiteFooter({ language }: { language: DocLanguage }) {
  return (
    <footer className="site-footer">
      <div className="site-footer__grid">
        <div className="site-footer__brand">
          <img src="/logo-light.png" alt="rtylr" />
          <p>{strings(language).tagline}</p>
        </div>
        {getFooterGroups(language).map((group) => (
          <div className="site-footer__group" key={group.label}>
            <h2>{group.label}</h2>
            <ul>
              {group.items.map(({ label, href, lang }) => (
                <li key={href}>
                  {href.startsWith('http') ? (
                    <a href={href} target="_blank" rel="noreferrer">{label}</a>
                  ) : (
                    <Link href={href} lang={lang}>{label}</Link>
                  )}
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
      <LanguageLinks language={language} />
      <div className="site-footer__bottom">
        <div>
          {language === 'en' && <Link href="/faq">Help</Link>}
          <a href="https://github.com/tryrtylr" target="_blank" rel="noreferrer">GitHub</a>
        </div>
        <span>© {new Date().getFullYear()} rtylr</span>
      </div>
    </footer>
  );
}
