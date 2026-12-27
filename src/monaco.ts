import { loader } from '@monaco-editor/react';
import * as monaco from 'monaco-editor';
import editorWorker from 'monaco-editor/esm/vs/editor/editor.worker?worker';
import jsonWorker from 'monaco-editor/esm/vs/language/json/json.worker?worker';
import cssWorker from 'monaco-editor/esm/vs/language/css/css.worker?worker';
import htmlWorker from 'monaco-editor/esm/vs/language/html/html.worker?worker';
import tsWorker from 'monaco-editor/esm/vs/language/typescript/ts.worker?worker';

// Monaco được bundle cục bộ (không tải từ CDN) để ứng dụng chạy hoàn toàn offline.
(self as unknown as { MonacoEnvironment: unknown }).MonacoEnvironment = {
  getWorker(_workerId: string, label: string) {
    if (label === 'json') return new jsonWorker();
    if (label === 'css' || label === 'scss' || label === 'less') return new cssWorker();
    if (label === 'html' || label === 'handlebars' || label === 'razor') return new htmlWorker();
    if (label === 'typescript' || label === 'javascript') return new tsWorker();
    return new editorWorker();
  },
};

loader.config({ monaco });

let themesDefined = false;

export function defineDeskThemes(): void {
  if (themesDefined) return;
  themesDefined = true;
  monaco.editor.defineTheme('desk-dark', {
    base: 'vs-dark',
    inherit: true,
    rules: [
      { token: 'comment', foreground: '6b7280', fontStyle: 'italic' },
      { token: 'keyword', foreground: 'c4a5ff' },
      { token: 'string', foreground: 'a5e0a0' },
      { token: 'number', foreground: 'f2b48c' },
      { token: 'type', foreground: '7dd3fc' },
      { token: 'function', foreground: '93c5fd' },
      { token: 'variable', foreground: 'e5e7eb' },
      { token: 'tag', foreground: 'f0a6ca' },
      { token: 'attribute.name', foreground: 'f2b48c' },
      { token: 'attribute.value', foreground: 'a5e0a0' },
    ],
    colors: {
      'editor.background': '#0f1117',
      'editor.foreground': '#d7dae3',
      'editorLineNumber.foreground': '#3f4554',
      'editorLineNumber.activeForeground': '#9aa3b5',
      'editor.lineHighlightBackground': '#151924',
      'editor.selectionBackground': '#2c3a5e',
      'editor.inactiveSelectionBackground': '#232c44',
      'editorCursor.foreground': '#f2b48c',
      'editorIndentGuide.background1': '#1d2230',
      'editorIndentGuide.activeBackground1': '#343c50',
      'editorWidget.background': '#151924',
      'editorWidget.border': '#262c3c',
      'editorSuggestWidget.background': '#151924',
      'editorHoverWidget.background': '#151924',
      'editorGutter.background': '#0f1117',
      'scrollbarSlider.background': '#2a314480',
      'scrollbarSlider.hoverBackground': '#3a445c99',
      'diffEditor.insertedTextBackground': '#1f4d2e66',
      'diffEditor.removedTextBackground': '#5a233066',
      'diffEditor.insertedLineBackground': '#16301f66',
      'diffEditor.removedLineBackground': '#3a1a2266',
      'focusBorder': '#3a445c',
    },
  });
}

defineDeskThemes();

export { monaco };
