import tseslint from 'typescript-eslint'
export default [
  {
    ignores: [
      'crates/replay-evidence/target/**',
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
