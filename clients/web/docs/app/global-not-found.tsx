import type { Metadata } from 'next';
import { RootDocument, rootMetadata } from '../components/root-document';

export const metadata: Metadata = {
  ...rootMetadata('en'),
  title: '404: This page could not be found.',
};

export default function GlobalNotFound() {
  return (
    <RootDocument language="en">
      <main className="not-found">
        <h1>404</h1>
        <p>This page could not be found.</p>
      </main>
    </RootDocument>
  );
}
