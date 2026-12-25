import type { Metadata } from 'next';
import { RootDocument, rootMetadata } from '../components/root-document';
import { DOC_LANGUAGES, directionOf, localPath } from '../lib/languages';
import { strings } from '../lib/strings';

export const metadata: Metadata = {
  ...rootMetadata('en'),
  title: `404: ${strings('en').pageNotFound}`,
};

// The host serves this one file for a missing address in any language.
export default function GlobalNotFound() {
  return (
    <RootDocument language="en">
      <main className="not-found">
        <h1>404</h1>
        {DOC_LANGUAGES.map((language) => (
          <section key={language} lang={language} dir={directionOf(language)}>
            <p>{strings(language).pageNotFound}</p>
            <a href={localPath(language, '/')}>{strings(language).backToHome}</a>
          </section>
        ))}
      </main>
    </RootDocument>
  );
}
