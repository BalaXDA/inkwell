// Small pure formatting helpers shared by the views.

export function wordCount(text: string): number {
  const trimmed = text.trim();
  if (!trimmed) return 0;
  return trimmed.split(/\s+/).length;
}

export function snippet(text: string, limit = 160): string {
  const flat = text.replace(/\s+/g, ' ').trim();
  if (flat.length <= limit) return flat;
  return `${flat.slice(0, limit - 1).trimEnd()}…`;
}

export function timeAgo(ms: number, now = Date.now()): string {
  if (!ms) return '';
  const diff = Math.max(0, now - ms);
  const minutes = Math.floor(diff / 60_000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days}d ago`;
  return new Date(ms).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}

export function fullDate(ms: number): string {
  if (!ms) return '';
  return new Date(ms).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}

export function initials(text: string): string {
  const words = text.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return '?';
  if (words.length === 1) return words[0].slice(0, 1).toUpperCase();
  return (words[0][0] + words[1][0]).toUpperCase();
}

export interface DiffPart {
  kind: 'same' | 'add' | 'del';
  text: string;
}

/// Word-level diff for the "Show changes" tab. Falls back to a whole-block
/// replace when the inputs are too large for the O(n·m) table.
export function diffWords(original: string, next: string): DiffPart[] {
  if (original === next) return [{ kind: 'same', text: original }];
  if (!original) return [{ kind: 'add', text: next }];
  if (!next) return [{ kind: 'del', text: original }];

  const tokenize = (text: string): string[] => text.match(/\S+\s*/g) ?? [];
  let a: string[] = tokenize(original);
  let b: string[] = tokenize(next);
  const parts: DiffPart[] = [];

  // Trim the common prefix and suffix first so only the middle is diffed.
  let prefix = 0;
  while (prefix < a.length && prefix < b.length && a[prefix] === b[prefix]) prefix += 1;
  if (prefix > 0) {
    parts.push({ kind: 'same', text: a.slice(0, prefix).join('') });
    a = a.slice(prefix);
    b = b.slice(prefix);
  }
  let suffix = 0;
  while (
    suffix < a.length &&
    suffix < b.length &&
    a[a.length - 1 - suffix] === b[b.length - 1 - suffix]
  ) {
    suffix += 1;
  }
  const tail = suffix > 0 ? a.slice(a.length - suffix).join('') : '';
  if (suffix > 0) {
    a = a.slice(0, a.length - suffix);
    b = b.slice(0, b.length - suffix);
  }

  const n = a.length;
  const m = b.length;
  if (n === 0 && m === 0) {
    if (tail) parts.push({ kind: 'same', text: tail });
    return mergeParts(parts);
  }
  if (n * m > 1_600_000) {
    if (n > 0) parts.push({ kind: 'del', text: a.join('') });
    if (m > 0) parts.push({ kind: 'add', text: b.join('') });
    if (tail) parts.push({ kind: 'same', text: tail });
    return mergeParts(parts);
  }

  // LCS length table.
  const width = m + 1;
  const table = new Uint32Array((n + 1) * width);
  for (let i = n - 1; i >= 0; i -= 1) {
    for (let j = m - 1; j >= 0; j -= 1) {
      table[i * width + j] =
        a[i] === b[j]
          ? table[(i + 1) * width + j + 1] + 1
          : Math.max(table[(i + 1) * width + j], table[i * width + j + 1]);
    }
  }
  const middle: DiffPart[] = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      middle.push({ kind: 'same', text: a[i] });
      i += 1;
      j += 1;
    } else if (table[(i + 1) * width + j] >= table[i * width + j + 1]) {
      middle.push({ kind: 'del', text: a[i] });
      i += 1;
    } else {
      middle.push({ kind: 'add', text: b[j] });
      j += 1;
    }
  }
  while (i < n) {
    middle.push({ kind: 'del', text: a[i] });
    i += 1;
  }
  while (j < m) {
    middle.push({ kind: 'add', text: b[j] });
    j += 1;
  }
  parts.push(...middle);
  if (tail) parts.push({ kind: 'same', text: tail });
  return mergeParts(parts);
}

function mergeParts(parts: DiffPart[]): DiffPart[] {
  const merged: DiffPart[] = [];
  for (const part of parts) {
    if (!part.text) continue;
    const last = merged[merged.length - 1];
    if (last && last.kind === part.kind) {
      last.text += part.text;
    } else {
      merged.push({ ...part });
    }
  }
  return merged;
}
