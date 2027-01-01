import { Suspense, useEffect, useState } from 'react';
import { injectTheme } from '@voxire/config';
import ReactDOM from 'react-dom/client';
import App from './App';
import { BrowserRouter } from 'react-router-dom';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { I18nextProvider } from 'react-i18next';
import i18next from './shared/services/api/i18next';
import { Toaster } from 'sonner';
import '@voxire/ui/toast.css';
import { bootObservability } from '@voxire/observability';
import './globals.css';
import { useThemeStore } from './shared/stores/themeStore';
import { sendOperatorTokenOnOrderChanges } from './shared/services/api/operatorToken';

// The hosted register and installed till share this entry point. Keep local
// profiles on their existing font stack without making a CDN request.
if (window.location.origin === 'https://pos.rtylr.com') {
  const fonts = document.createElement('link');
  fonts.rel = 'stylesheet';
  fonts.href = 'https://cdn.overbuilt.sh/fonts/v1/font.css?rev=1.010';
  document.head.appendChild(fonts);
  document.documentElement.classList.add('hosted-pos');
}

const POSNotifications = () => {
  const theme = useThemeStore((state) => state.theme);
  return (
    <div data-theme={theme}>
      <Toaster className="rtylr-toaster" expand={false} offset={20} mobileOffset={16} />
    </div>
  );
};

const I18nGate: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const isReady = () => i18next.isInitialized && i18next.hasLoadedNamespace('translation');
  const [ready, setReady] = useState(isReady);

  useEffect(() => {
    if (isReady()) {
      setReady(true);
      return undefined;
    }

    const markReady = () => {
      if (isReady()) setReady(true);
    };

    i18next.on('initialized', markReady);
    i18next.on('loaded', markReady);

    return () => {
      i18next.off('initialized', markReady);
      i18next.off('loaded', markReady);
    };
  }, []);

  if (!ready) {
    return (
      <div className="min-h-screen bg-pos-bg text-pos-text flex items-center justify-center">
        <div className="text-3xl font-bold tracking-tight">rtylr</div>
      </div>
    );
  }

  return <>{children}</>;
};

injectTheme();

bootObservability({ app: 'rtylr-pos' });

const rootElement = document.getElementById('root');
const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: 1,
      staleTime: 30_000,
    },
  },
});

sendOperatorTokenOnOrderChanges();

if (rootElement) {
  ReactDOM.createRoot(rootElement).render(
    <Suspense fallback={null}>
      <I18nextProvider i18n={i18next}>
        <I18nGate>
          <QueryClientProvider client={queryClient}>
            <BrowserRouter>
              <App />
              <POSNotifications />
            </BrowserRouter>
          </QueryClientProvider>
        </I18nGate>
      </I18nextProvider>
    </Suspense>
  );
}
