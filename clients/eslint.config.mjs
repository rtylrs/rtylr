// Flat ESLint config for the monorepo. Intentionally conservative: the rules
// that catch real bugs (rules-of-hooks, no-debugger) are errors; stylistic and
// large-surface rules are warnings so they surface in the editor/CI logs
// without turning the whole existing codebase red. Tighten over time.
import tseslint from 'typescript-eslint';
import reactHooks from 'eslint-plugin-react-hooks';
import prettier from 'eslint-config-prettier';

export default tseslint.config(
  {
    ignores: [
      '**/dist/**',
      '**/build/**',
      '**/node_modules/**',
      '**/coverage/**',
      '**/*.config.{js,ts,mjs,cjs}',
      '**/*.d.ts',
      'web/landing/.next/**',
      'dist/**',
      // Scratch files written by the Remember plugin. They are gitignored but
      // still reachable by the
      // linter, and one of them fails `no-unused-expressions`, which failed
      // `pnpm lint` and the pre-commit hook for every unrelated change.
      '**/.remember/**',
    ],
  },
  ...tseslint.configs.recommended,
  {
    files: ['**/*.{ts,tsx,js,jsx,mjs,cjs}'],
    plugins: { 'react-hooks': reactHooks },
    rules: {
      // Real-bug rules — errors.
      'react-hooks/rules-of-hooks': 'error',
      'no-debugger': 'error',

      // High-signal but large-surface — warn for now.
      'react-hooks/exhaustive-deps': 'warn',
      'no-console': ['warn', { allow: ['warn', 'error'] }],
      '@typescript-eslint/no-explicit-any': 'warn',
      '@typescript-eslint/no-unused-vars': [
        'warn',
        { argsIgnorePattern: '^_', varsIgnorePattern: '^_', caughtErrorsIgnorePattern: '^_' },
      ],
      '@typescript-eslint/ban-ts-comment': 'warn',
      '@typescript-eslint/no-empty-object-type': 'warn',
      '@typescript-eslint/no-non-null-assertion': 'off',
    },
  },
  {
    // Portal dialogs go through the portal's own Dialog (shared/components/ui/dialog),
    // which adds its frame, spacing and translated close label.
    files: ['app/src/**/*.{ts,tsx}', 'app/entrypoints/**/*.{ts,tsx}'],
    ignores: ['app/src/shared/components/ui/dialog.tsx', '**/*.test.{ts,tsx}'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          paths: [
            {
              name: '@voxire/ui',
              importNames: [
                'Dialog',
                'DialogContent',
                'DialogHeader',
                'DialogTitle',
                'DialogDescription',
                'DialogTrigger',
                'DialogClose',
                'DialogPortal',
                'DialogOverlay',
              ],
              message: "Use the Portal's Dialog from shared/components/ui instead.",
            },
          ],
        },
      ],
    },
  },
  {
    // The till gives its texts to React only, through I18nextProvider. Its tests
    // also register them globally, so they cannot show that getI18n() is empty.
    files: ['pos/src/**/*.{ts,tsx}'],
    rules: {
      'no-restricted-imports': [
        'error',
        {
          paths: [
            {
              name: 'react-i18next',
              importNames: ['getI18n'],
              message: 'getI18n() is empty in the till. Pass t from the screen, or throw a TranslatableError.',
            },
          ],
        },
      ],
    },
  },
  prettier
);
