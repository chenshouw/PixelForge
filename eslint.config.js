import js from '@eslint/js';
import tseslint from 'typescript-eslint';

const restrict = (patterns) => ['error', { patterns }];

export default [
  { ignores: ['dist/**', 'node_modules/**', 'src-tauri/**', 'output/**', '.workbuddy/**'] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ['src/components/**/*.{ts,tsx}'],
    rules: {
      'no-restricted-imports': restrict([
        { group: ['@tauri-apps/*'], message: '组件不得直接调用 IPC，请经 hooks 层。' },
        { group: ['*/hooks/*'], message: '组件不得直接引用 hooks，请由视图层传入回调。' },
      ]),
    },
  },
  {
    files: ['src/hooks/**/*.{ts,tsx}'],
    rules: {
      'no-restricted-imports': restrict([
        { group: ['*/components/*'], message: 'hooks 不得依赖组件。' },
        { group: ['*/views/*'], message: 'hooks 不得依赖视图。' },
      ]),
    },
  },
  {
    files: ['src/store/**/*.{ts,tsx}'],
    rules: {
      'no-restricted-imports': restrict([
        { group: ['@tauri-apps/*'], message: 'store 不得直接调用 IPC，请经 hooks 层。' },
        { group: ['*/hooks/*'], message: 'store 不得反向依赖 hooks。' },
        { group: ['*/components/*'], message: 'store 不得依赖组件。' },
      ]),
    },
  },
];
