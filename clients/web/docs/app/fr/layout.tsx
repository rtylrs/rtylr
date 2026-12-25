import type { ReactNode } from 'react';
import { RootDocument, rootMetadata } from '../../components/root-document';

export const metadata = rootMetadata('fr');

export default function FrenchRootLayout({ children }: Readonly<{ children: ReactNode }>) {
  return <RootDocument language="fr">{children}</RootDocument>;
}
