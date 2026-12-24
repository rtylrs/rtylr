import React, { lazy, Suspense } from 'react';
import { createRoot } from 'react-dom/client';
import { ErrorBoundary } from '../../../../packages/ui/src/components/ErrorBoundary';

const Page = lazy(() => import('./Page'));

createRoot(document.getElementById('root')!).render(
  <ErrorBoundary>
    <Suspense fallback={<p>Loading</p>}>
      <Page />
    </Suspense>
  </ErrorBoundary>
);
