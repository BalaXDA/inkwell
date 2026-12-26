// Icon names per action — only used as visual cues.

import type { WritingAction } from './types';

export function actionIcon(action: WritingAction): string {
  switch (action.id) {
    case 'builtin.proofread':
      return 'circle-check';
    case 'builtin.rewrite':
      return 'refresh';
    case 'builtin.concise':
      return 'minimize';
    case 'builtin.friendly':
      return 'smile';
    case 'builtin.professional':
      return 'briefcase';
    case 'builtin.options':
      return 'list';
    case 'builtin.translate':
      return 'globe';
    case 'builtin.summarize':
      return 'file-text';
    case 'builtin.keypoints':
      return 'list';
    case 'builtin.table':
      return 'table';
    case 'builtin.reply':
      return 'message-square';
    case 'custom':
    case 'refined':
      return 'sparkles';
    default:
      return action.kind === 'summary' ? 'message-square' : 'edit';
  }
}
