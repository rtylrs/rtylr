import type { ReactNode } from 'react';
import { RootDocument, rootMetadata } from '../../components/root-document';

export const metadata = rootMetadata('ar');

export default function ArabicRootLayout({ children }: Readonly<{ children: ReactNode }>) {
  return <RootDocument language="ar">{children}</RootDocument>;
}
