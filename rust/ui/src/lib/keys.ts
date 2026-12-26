// Keyboard accelerator capture and display. Accelerator strings use the same
// names as the Rust global-shortcut parser: "Control+Alt+Space".

const MODIFIER_KEYS = new Set([
  'Shift',
  'Control',
  'Alt',
  'Meta',
  'AltGraph',
  'CapsLock',
  'Fn',
  'FnLock',
  'NumLock',
  'ScrollLock',
  'OS',
]);

const CODE_PATTERN =
  /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4])|Space|Enter|Tab|Backspace|Delete|Escape|Arrow(Up|Down|Left|Right)|Home|End|PageUp|PageDown|Insert|Minus|Equal|BracketLeft|BracketRight|Backslash|Semicolon|Quote|Comma|Period|Slash|Backquote|Numpad[0-9]|Numpad(Add|Subtract|Multiply|Divide|Decimal|Enter|Equal))$/;

/// Canonical key token stored in accelerators: "P" instead of "KeyP", "4"
/// instead of "Digit4"; other keys keep their DOM code ("Space", "F5").
function acceleratorKey(code: string): string {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  return code;
}

/// Returns a canonical accelerator for a keydown event, or null for a bare
/// modifier press or a key Inkwell can't record.
export function eventToAccelerator(event: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(event.key) || event.code === 'MetaLeft' || event.code === 'MetaRight') {
    return null;
  }
  if (!CODE_PATTERN.test(event.code)) return null;
  const parts: string[] = [];
  if (event.ctrlKey) parts.push('Control');
  if (event.altKey) parts.push('Alt');
  if (event.shiftKey) parts.push('Shift');
  if (event.metaKey) parts.push('Super');
  parts.push(acceleratorKey(event.code));
  return parts.join('+');
}

const MAC_KEY_LABELS: Record<string, string> = {
  Enter: '↩',
  Tab: '⇥',
  Backspace: '⌫',
  Escape: '⎋',
  Delete: '⌦',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  Home: '↖',
  End: '↘',
  PageUp: '⇞',
  PageDown: '⇟',
  CapsLock: 'Caps Lock',
  NumLock: 'Num Lock',
  PrintScreen: 'Print Screen',
  ScrollLock: 'Scroll Lock',
  Backquote: '`',
  Backslash: '\\',
  BracketLeft: '[',
  BracketRight: ']',
  Comma: ',',
  Equal: '=',
  Minus: '-',
  Period: '.',
  Quote: "'",
  Semicolon: ';',
  Slash: '/',
};

const OTHER_KEY_LABELS: Record<string, string> = {
  Enter: 'Enter',
  Tab: 'Tab',
  Backspace: 'Backspace',
  Escape: 'Esc',
  Delete: 'Delete',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  Home: 'Home',
  End: 'End',
  PageUp: 'PgUp',
  PageDown: 'PgDn',
  Insert: 'Insert',
  CapsLock: 'Caps Lock',
  NumLock: 'Num Lock',
  PrintScreen: 'Print Screen',
  ScrollLock: 'Scroll Lock',
  Pause: 'Pause',
  Backquote: '`',
  Backslash: '\\',
  BracketLeft: '[',
  BracketRight: ']',
  Comma: ',',
  Equal: '=',
  Minus: '-',
  Period: '.',
  Quote: "'",
  Semicolon: ';',
  Slash: '/',
};

export function keyLabel(code: string, mac: boolean): string {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^Numpad[0-9]$/.test(code)) return `Num ${code.slice(6)}`;
  const numpad: Record<string, string> = {
    NumpadAdd: 'Num +',
    NumpadSubtract: 'Num -',
    NumpadMultiply: 'Num *',
    NumpadDivide: 'Num /',
    NumpadDecimal: 'Num .',
    NumpadEnter: 'Num Enter',
    NumpadEqual: 'Num =',
  };
  if (numpad[code]) return numpad[code];
  const table = mac ? MAC_KEY_LABELS : OTHER_KEY_LABELS;
  return table[code] ?? code;
}

/// Human-readable shortcut: `⌃⌥Space` on macOS, `Ctrl+Alt+Space` on Windows.
export function formatAccelerator(accelerator: string | undefined | null, mac: boolean): string {
  if (!accelerator) return '';
  const tokens = accelerator.split('+').map((token) => token.trim());
  if (tokens.length === 0) return '';
  const mods: string[] = [];
  let key = '';
  for (const token of tokens) {
    const upper = token.toUpperCase();
    if (['CONTROL', 'CTRL'].includes(upper)) mods.push('Control');
    else if (['ALT', 'OPTION'].includes(upper)) mods.push('Alt');
    else if (upper === 'SHIFT') mods.push('Shift');
    else if (['SUPER', 'COMMAND', 'CMD', 'META'].includes(upper)) mods.push('Super');
    else key = token;
  }
  const label = keyLabel(key, mac);
  if (mac) {
    let out = '';
    if (mods.includes('Control')) out += '⌃';
    if (mods.includes('Alt')) out += '⌥';
    if (mods.includes('Shift')) out += '⇧';
    if (mods.includes('Super')) out += '⌘';
    return out + label;
  }
  const ordered: string[] = [];
  if (mods.includes('Control')) ordered.push('Ctrl');
  if (mods.includes('Alt')) ordered.push('Alt');
  if (mods.includes('Shift')) ordered.push('Shift');
  if (mods.includes('Super')) ordered.push('Win');
  ordered.push(label);
  return ordered.join('+');
}

/// Modifier symbols for inline hints like "⌘↵" or "Ctrl+Enter".
export function enterHint(mac: boolean): string {
  return mac ? '↵' : 'Enter';
}

export function escapeHint(mac: boolean): string {
  return mac ? 'esc' : 'Esc';
}
