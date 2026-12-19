import tseslint from 'typescript-eslint'
export default [
  {
    ignores: [
      'dist/**',
      '.local/**',
      '.gate-logs/**',
      'node_modules/**',
      'test-results/**',
      'playwright-report/**',
      'coverage/**',
    ],
  },
  ...tseslint.configs.recommended,
]
