import React from 'react';
import { createRoot } from 'react-dom/client';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import CaretPanel from '../packages/caret/src/components/CaretPanel';
import { CaretHostProvider } from '../packages/caret/src/host';
import { useCaretStore } from '../packages/caret/src/stores/caretStore';
useCaretStore.getState().open();
createRoot(document.getElementById('root')!).render(
  <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
    <CaretHostProvider value={{}}>
      <CaretPanel appId="dash" userId={1} variant="fullscreen" apiBaseUrl={location.origin} />
    </CaretHostProvider>
  </QueryClientProvider>
);
