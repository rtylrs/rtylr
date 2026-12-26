import type { Plugin } from 'vite';

// Inline the first frame in both entrypoints, before React or the font CDN is ready.
export function startupScreen(): Plugin {
  return {
    name: 'rtylr-startup',
    transformIndexHtml(html) {
      return html.replace('</head>', `<style>
        .rtylr-startup {
          position: fixed;
          inset: 0;
          display: grid;
          place-content: center;
          justify-items: center;
          gap: 24px;
          background: #fff;
          color: #4583c4;
        }
        .rtylr-startup::before {
          content: "";
          width: min(120px, 50vw);
          height: 82px;
          background: url("/logo-dark.png") center / contain no-repeat;
        }
        [data-theme="dark"] .rtylr-startup { background: #0a0a0a; color: #79b6f5; }
        [data-theme="dark"] .rtylr-startup::before { background-image: url("/logo.png"); }
        .rtylr-startup::after {
          content: "";
          width: min(112px, 50vw);
          height: 4px;
          border-radius: 4px;
          background: linear-gradient(currentColor,currentColor) left center / 40% 100% no-repeat #4583c430;
          animation: rtylr-loading 1s ease-in-out infinite alternate;
        }
        @keyframes rtylr-loading { to { background-position: right center; } }
        @media (prefers-reduced-motion: reduce) {
          .rtylr-startup::after { animation: none; background-position: center; }
        }
      </style></head>`);
    },
  };
}
