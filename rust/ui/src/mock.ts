// Development-only harness: renders the real UI against a mocked Tauri
// backend so every page, panel phase and chat state can be previewed in a
// browser. Loaded only by mock.html, which is not part of the app bundle.
//
// Examples:
//   /mock.html#/home?theme=dark
//   /mock.html#/models?platform=windows&theme=light
//   /mock.html#/panel?phase=done
//   /mock.html?window=chat-demo#/panel?state=chat

import { mount } from 'svelte';
import App from './App.svelte';
import './app.css';
import './styles/page.css';
import type {
  AppInfo,
  AppSnapshot,
  ChatSnapshot,
  HistoryEntry,
  PanelSnapshot,
  SaveOutcome,
  Settings,
  WritingAction,
} from './lib/types';

const hash = location.hash;
const hashQuery = hash.includes('?') ? hash.slice(hash.indexOf('?') + 1) : '';
const searchQuery = location.search.replace(/^\?/, '');
const params = new URLSearchParams([hashQuery, searchQuery].filter(Boolean).join('&'));
const windowMode = params.get('window') ?? 'main';
const platform = params.get('platform') ?? 'macos';
const isMac = platform === 'macos';
const theme = params.get('theme') ?? 'dark';
const provider = params.get('provider') ?? 'gemini';
const route = hash.replace(/^#\/?/, '').split('?')[0] || 'home';

const now = Date.now();

const ACTIONS: WritingAction[] = [
  {
    id: 'builtin.proofread',
    name: 'Proofread',
    instruction:
      "Proofread the text: fix spelling, grammar, punctuation, and capitalization errors. Keep the author's meaning, tone, and style intact and make no unnecessary changes.",
    kind: 'inline',
    isBuiltIn: true,
  },
  {
    id: 'builtin.rewrite',
    name: 'Rewrite',
    instruction:
      'Rewrite the text to improve clarity, flow, and word choice while preserving its meaning, tone, and level of detail.',
    kind: 'inline',
    isBuiltIn: true,
  },
  {
    id: 'builtin.concise',
    name: 'Concise',
    instruction:
      'Make the text more concise: remove filler and redundancy, tighten the phrasing, and keep every important point and the original tone.',
    kind: 'inline',
    isBuiltIn: true,
  },
  {
    id: 'builtin.friendly',
    name: 'Friendly',
    instruction:
      'Rewrite the text in a warm, friendly, and approachable tone while keeping its meaning.',
    kind: 'inline',
    isBuiltIn: true,
  },
  {
    id: 'builtin.professional',
    name: 'Professional',
    instruction:
      'Rewrite the text in a clear, polished, and professional tone while keeping its meaning. Remove slang and casual phrasing.',
    kind: 'inline',
    isBuiltIn: true,
  },
  {
    id: 'builtin.options',
    name: '3 Options',
    instruction:
      'Write three different improved versions of the text, keeping its meaning. Separate the versions with a line containing only ---. Do not number or label them.',
    kind: 'inline',
    isBuiltIn: true,
  },
  {
    id: 'builtin.summarize',
    name: 'Summarize',
    instruction:
      'Summarize the content clearly and concisely, capturing the main ideas and the most important supporting details.',
    kind: 'summary',
    isBuiltIn: true,
  },
  {
    id: 'builtin.keypoints',
    name: 'Key Points',
    instruction:
      'Extract the key points from the content as a concise Markdown bulleted list. Each bullet should be a short, self-contained takeaway.',
    kind: 'summary',
    isBuiltIn: true,
  },
  {
    id: 'builtin.table',
    name: 'Table',
    instruction:
      'Convert the content into a clear, well-structured Markdown table with a header row and concise cells. Choose columns that best organize the information.',
    kind: 'summary',
    isBuiltIn: true,
  },
  {
    id: 'builtin.reply',
    name: 'Draft Reply',
    instruction:
      'The content is a message the user received. Draft a reply to it in the same language and a matching tone. Output only the reply. Do not invent facts, dates or commitments; use a [placeholder] where the user must decide.',
    kind: 'summary',
    isBuiltIn: true,
  },
];

const OLLAMA_ACTIONS: WritingAction[] = [
  {
    id: 'builtin.translate',
    name: 'Translate',
    instruction: 'Translate the text into the target language. Keep the original tone and formatting.',
    kind: 'inline',
    isBuiltIn: true,
  },
];

const customCommands: WritingAction[] = params.get('empty') === '1'
  ? []
  : [
      {
        id: 'cmd-shorten',
        name: 'Shorten for Slack',
        instruction:
          'Rewrite this as a short, casual Slack message in two sentences or fewer, keeping every decision and date.',
        kind: 'inline',
        isBuiltIn: false,
      },
      {
        id: 'cmd-followup',
        name: 'Follow-up Email',
        instruction:
          'Write a polite follow-up email based on the selected text. Keep it under 120 words and end with a clear question.',
        kind: 'summary',
        isBuiltIn: false,
      },
    ];

const sampleHistory: HistoryEntry[] = params.get('nohistory') === '1'
  ? []
  : [
      {
        id: 'h1',
        date: now - 1000 * 60 * 4,
        action: 'Proofread',
        original:
          'hi team, just wanted to quickly check in and see if we are still on track for the launch next week?',
        result:
          'Hi team, I wanted to check in and see if we are still on track for the launch next week.',
      },
      {
        id: 'h2',
        date: now - 1000 * 60 * 38,
        action: 'Friendly',
        original:
          'Please send me the updated API spec when you have a chance. I need it before Thursday.',
        result:
          'Hey! Whenever you get a moment, could you send over the updated API spec? I need it before Thursday.',
      },
      {
        id: 'h3',
        date: now - 1000 * 60 * 60 * 5,
        action: 'Concise',
        original:
          'We are moving the new onboarding flow launch by two days to resolve some edge cases that came up during testing.',
        result: 'We are moving the onboarding launch by two days to resolve edge cases found in testing.',
      },
      {
        id: 'h4',
        date: now - 1000 * 60 * 60 * 26,
        action: 'Summarize',
        original:
          'Reduced cold start by 42% by migrating the token cache to Keychain, and the beta is ready for testing.',
        result: 'Cold start is down 42% after moving the token cache; beta is ready for testing.',
      },
  ];

const hotkeys: Record<string, string> = params.get('nohotkeys') === '1'
  ? { main: 'Control+Alt+Space' }
  : {
      main: 'Control+Alt+Space',
      'builtin.proofread': 'Control+Alt+P',
      'builtin.rewrite': 'Control+Alt+R',
      'builtin.summarize': 'Control+Alt+S',
      'cmd-shorten': 'Control+Alt+Shift+S',
    };

const settings: Settings = {
  provider,
  modelChoice: provider === 'ollama' ? '' : '',
  autoModel: 'gemini-2.5-flash-lite',
  ollamaUrl: 'http://localhost:11434',
  ollamaModel: provider === 'ollama' ? 'llama3.2:latest' : '',
  keepFormatting: true,
  historyEnabled: params.get('history') !== 'off',
  autoUpdateCheck: true,
  lastUpdateCheck: null,
  notifiedVersion: '',
  hotkeys,
  appTones: params.get('empty') === '1'
    ? []
    : [
        { appId: 'com.tinyspeck.slackmacgap', appName: 'Slack', tone: 'casual and brief' },
        { appId: 'com.apple.mail', appName: 'Mail', tone: 'formal and clear' },
      ],
  dictionaryText: 'Inkwell, BalaXDA, Ollama, Stitch',
  translationLanguage: 'English',
  customCommands: JSON.parse(JSON.stringify(customCommands)),
  appearance: theme,
  welcomeDismissed: params.get('welcome') !== '1',
  launchAtLogin: false,
};

const actions = [...ACTIONS, ...OLLAMA_ACTIONS, ...customCommands];

let modelStatus = params.get('modelstatus') ?? '';
let ollamaStatus = params.get('ollamastatus') ?? '';
let accessible = params.get('accessible') !== '0';

const snapshot: AppSnapshot = {
  version: '2.0.0',
  platform,
  keyStorageName: isMac ? 'Keychain' : 'Credential Manager',
  settings,
  actions,
  hasKey: provider === 'ollama' ? params.get('nokey') === '1' || false : params.get('nokey') !== '1',
  models: [
    'gemini-2.5-flash-lite',
    'gemini-2.5-flash',
    'gemini-2.5-pro',
    'gemini-2.0-flash-lite',
    'gemini-2.0-flash',
  ],
  modelStatus,
  ollamaModels: provider === 'ollama' ? ['llama3.2:latest', 'qwen2.5:7b', 'mistral:latest'] : [],
  ollamaStatus,
  accessible,
  accessibilitySupported: isMac,
  refusedShortcuts: params.get('refused') === '1' ? ['main'] : [],
  history: sampleHistory,
  canUndo: false,
  update: { status: '', version: '', page: '', message: '' },
  translationLanguages: [
    'English',
    'Hindi',
    'Spanish',
    'French',
    'German',
    'Portuguese',
    'Italian',
    'Japanese',
    'Korean',
    'Chinese (Simplified)',
    'Arabic',
    'Russian',
    'Bengali',
  ],
  currentModel: provider === 'ollama' ? settings.ollamaModel : settings.modelChoice || settings.autoModel,
  providerLabel:
    provider === 'ollama'
      ? `Ollama · ${settings.ollamaModel || 'no model'}`
      : `Google Gemini · ${settings.modelChoice || settings.autoModel}`,
};

// ---------- Mock event + IPC plumbing ----------

let nextCallback = 1;
const callbacks = new Map<number, (message: unknown) => void>();
let nextEvent = 1;
const listeners = new Map<number, { event: string; handler: number }>();

function emit(event: string, payload: unknown) {
  for (const [, entry] of listeners) {
    if (entry.event !== event) continue;
    const cb = callbacks.get(entry.handler);
    cb?.({ event, id: entry.event, payload });
  }
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function normalizeAccelerator(accelerator: string): string {
  return accelerator
    .split('+')
    .map((token) => {
      const t = token.trim().toUpperCase();
      if (t === 'CTRL' || t === 'CONTROL') return 'Control';
      if (t === 'ALT' || t === 'OPTION') return 'Alt';
      if (t === 'SHIFT') return 'Shift';
      if (t === 'SUPER' || t === 'CMD' || t === 'COMMAND' || t === 'META') return 'Super';
      if (/^KEY[A-Z]$/.test(t)) return t.slice(3);
      if (/^DIGIT[0-9]$/.test(t)) return t.slice(5);
      return token.trim().toLowerCase();
    })
    .sort((a, b) => {
      const order = (v: string) => (['Control', 'Alt', 'Shift', 'Super'].includes(v) ? v : `~${v}`);
      return order(a) < order(b) ? -1 : 1;
    })
    .join('+');
}

function applySettings(next: Settings): SaveOutcome {
  // Minimal mirror of the Rust sanitising: usable modifiers, no duplicates.
  let shortcutError = '';
  const seen = new Map<string, string>();
  if (JSON.stringify(next.hotkeys) !== JSON.stringify(snapshot.settings.hotkeys)) {
    for (const [id, accelerator] of Object.entries(next.hotkeys)) {
      const parts = accelerator.split('+').map((t) => t.trim());
      const hasModifier = parts.slice(0, -1).some((t) => /^(control|ctrl|alt|option|super|cmd|command|meta)$/i.test(t));
      if (!hasModifier) {
        shortcutError = snapshot.platform === 'macos' ? 'Add ⌘, ⌥, or ⌃ to this shortcut.' : 'Add Ctrl, Alt, or Win to this shortcut.';
        break;
      }
      const key = normalizeAccelerator(accelerator);
      if (seen.has(key)) {
        shortcutError = `${accelerator} is already used in Inkwell.`;
        break;
      }
      seen.set(key, id);
    }
    if (shortcutError) next.hotkeys = clone(snapshot.settings.hotkeys);
  }
  if (!next.hotkeys.main) next.hotkeys.main = snapshot.settings.hotkeys.main;
  snapshot.settings = clone(next);
  snapshot.actions = [...ACTIONS, ...OLLAMA_ACTIONS, ...clone(next.customCommands)];
  snapshot.providerLabel =
    next.provider === 'ollama'
      ? `Ollama · ${next.ollamaModel || 'no model'}`
      : `Google Gemini · ${next.modelChoice || next.autoModel}`;
  snapshot.currentModel =
    next.provider === 'ollama' ? next.ollamaModel : next.modelChoice || next.autoModel;
  emit('state:update', clone(snapshot));
  return { state: clone(snapshot), shortcutError };
}

const runningApps: AppInfo[] = [
  { appId: 'com.tinyspeck.slackmacgap', appName: 'Slack' },
  { appId: 'com.apple.mail', appName: 'Mail' },
  { appId: 'com.google.Chrome', appName: 'Google Chrome' },
  { appId: 'com.microsoft.Word', appName: 'Microsoft Word' },
  { appId: 'com.apple.Notes', appName: 'Notes' },
  { appId: 'com.apple.TextEdit', appName: 'TextEdit' },
];

const panelParams = params;
const selection =
  'hey team, just wanted to quickly check in and see if we are still on track for the launch next week? we had a couple of open questions about the onboarding emails and the pricing page copy.';
const resultText =
  'Hi team, I wanted to check in and see if we are still on track for the launch next week. We still have a couple of open questions about the onboarding emails and the pricing page copy.';

function buildPanel(): PanelSnapshot {
  const phase = (panelParams.get('phase') ?? 'choosing') as PanelSnapshot['phase'];
  const base: PanelSnapshot = {
    phase,
    selection,
    snippet: selection,
    actions,
    activeAction: null,
    resultText: '',
    finalText: '',
    options: [],
    selectedOption: 0,
    error: '',
    needsSettings: false,
    providerLabel: snapshot.providerLabel,
    appName: 'Mail',
  };
  const proofread = ACTIONS[0];
  if (phase === 'streaming') {
    base.activeAction = proofread;
    base.resultText =
      'Hi team, I wanted to check in and see if we are still on track for the launch next week.';
  } else if (phase === 'done') {
    if (panelParams.get('options') === '1') {
      base.activeAction = ACTIONS[5];
      base.options = [
        'Hi team, quick check-in: are we still on track for next week\u2019s launch? We have a few open questions about the onboarding emails and pricing page copy.',
        'Hey team \u2014 just checking in on the launch for next week. Could we clear up the remaining questions about onboarding emails and pricing copy?',
        'Hi team, I wanted to confirm we are still on track for the launch next week. A couple of questions remain about the onboarding emails and pricing page copy.',
      ];
      base.resultText = base.options[0];
      base.finalText = base.options[0];
      base.selectedOption = 0;
    } else if (panelParams.get('long') === '1') {
      base.activeAction = ACTIONS[6];
      base.resultText =
        '## Summary\n\nThe team is checking in on next week\u2019s launch. Two topics still need answers before then:\n\n- **Onboarding emails** \u2014 final copy and timing.\n- **Pricing page** \u2014 plan names and the annual discount.\n\n> Next step: confirm owners for each item by Thursday.\n\n| Topic | Owner | Due |\n| --- | --- | --- |\n| Onboarding emails | Maya | Tue |\n| Pricing page | Sam | Wed |';
      base.finalText = base.resultText;
    } else {
      base.activeAction = proofread;
      base.resultText = resultText;
      base.finalText = resultText;
    }
  } else if (phase === 'failed') {
    base.activeAction = ACTIONS[1];
    base.error =
      "Inkwell couldn't reach Google Gemini. Check your internet connection, or try Ollama in Settings.";
    base.needsSettings = true;
  }
  return base;
}

let panel = buildPanel();

function buildChat(): ChatSnapshot {
  const state = panelParams.get('state') ?? 'empty';
  const base: ChatSnapshot = {
    id: windowMode.replace(/^chat-/, ''),
    title: panelParams.get('title') ?? 'Inkwell Chat',
    kind: panelParams.get('kind') ?? 'chat',
    messages: [],
    isGenerating: false,
    providerLabel: snapshot.providerLabel,
  };
  if (state === 'conversation') {
    base.messages = [
      {
        id: 'm1',
        role: 'user',
        text: 'Help me say no to a meeting without sounding dismissive.',
        isStreaming: false,
        error: null,
      },
      {
        id: 'm2',
        role: 'assistant',
        text: "Here's a short reply that stays warm while holding the boundary:\n\n> Thanks for the invite! I can't make this one, but I'd love to catch up another time \u2014 feel free to send over any notes or decisions I should know about.\n\nA few tips:\n\n- **Keep it brief** \u2014 one or two sentences is plenty.\n- Offer an **alternative** if you genuinely want to stay involved.\n- Skip the long excuse; a simple \"I can't make it\" is fine.\n\nWant me to make it more casual or more formal?",
        isStreaming: false,
        error: null,
      },
    ];
  } else if (state === 'streaming') {
    base.isGenerating = true;
    base.messages = [
      {
        id: 'm1',
        role: 'user',
        text: 'Write a two-line thank you note to the team after a launch.',
        isStreaming: false,
        error: null,
      },
      {
        id: 'm2',
        role: 'assistant',
        text: 'Thanks everyone for the late nights and careful reviews \u2014 the launch went smoothly because of you.\n\n',
        isStreaming: true,
        error: null,
      },
    ];
  } else if (state === 'error') {
    base.messages = [
      {
        id: 'm1',
        role: 'user',
        text: 'Summarize this article for me.',
        isStreaming: false,
        error: null,
      },
      {
        id: 'm2',
        role: 'assistant',
        text: '',
        isStreaming: false,
        error: "Inkwell couldn't reach Google Gemini. Check your internet connection and try again.",
      },
    ];
  } else if (state === 'summary') {
    base.title = 'Summary';
    base.kind = 'summary';
    base.messages = [
      {
        id: 'm1',
        role: 'user',
        text: 'Hi team, I wanted to check in and see if we are still on track for the launch next week.',
        isStreaming: false,
        error: null,
      },
      {
        id: 'm2',
        role: 'assistant',
        text: 'The team is checking whether the launch is still on track for next week.',
        isStreaming: false,
        error: null,
      },
    ];
  }
  return base;
}

let chat = buildChat();

async function invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
  switch (cmd) {
    case 'plugin:event|listen': {
      const id = nextEvent++;
      listeners.set(id, {
        event: args.event as string,
        handler: args.handler as number,
      });
      return id;
    }
    case 'plugin:event|unlisten': {
      listeners.delete(args.eventId as number);
      return null;
    }
    case 'get_state':
      return clone(snapshot);
    case 'take_pending_route':
      return null;
    case 'save_settings': {
      return applySettings(clone(args.settings as Settings));
    }
    case 'save_api_key': {
      snapshot.hasKey = true;
      snapshot.modelStatus = '';
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'remove_api_key': {
      snapshot.hasKey = false;
      snapshot.models = [];
      snapshot.modelStatus = '';
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'refresh_models': {
      snapshot.modelStatus = snapshot.hasKey ? '' : 'Add your Gemini API key in Settings first.';
      if (snapshot.hasKey) snapshot.modelStatus = 'Couldn\u2019t load models. Check your connection.';
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'refresh_ollama_models': {
      const url = args.url as string | null;
      if (url) snapshot.settings.ollamaUrl = url.trim().replace(/\/+$/, '') || 'http://localhost:11434';
      snapshot.ollamaModels = ['llama3.2:latest', 'qwen2.5:7b', 'mistral:latest'];
      snapshot.ollamaStatus = '';
      if (!snapshot.ollamaModels.includes(snapshot.settings.ollamaModel)) {
        snapshot.settings.ollamaModel = snapshot.ollamaModels[0];
      }
      snapshot.currentModel = snapshot.settings.ollamaModel;
      snapshot.providerLabel = `Ollama · ${snapshot.settings.ollamaModel}`;
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'check_accessibility': {
      if (args.prompt) accessible = true;
      snapshot.accessible = accessible;
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'open_accessibility_settings':
      return null;
    case 'set_launch_at_login': {
      snapshot.settings.launchAtLogin = Boolean(args.enabled);
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'dismiss_welcome': {
      snapshot.settings.welcomeDismissed = true;
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'clear_history': {
      snapshot.history = [];
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'running_apps':
      await new Promise((resolve) => setTimeout(resolve, 250));
      return runningApps;
    case 'check_for_updates': {
      snapshot.update = {
        status: 'available',
        version: '2.0.1',
        page: 'https://github.com/BalaXDA/inkwell/releases',
        message: 'Version 2.0.1 is available.',
      };
      emit('state:update', clone(snapshot));
      return clone(snapshot);
    }
    case 'open_chat':
      console.log('[mock] open_chat');
      return null;
    case 'open_external':
      console.log('[mock] open_external', args.url);
      return null;
    case 'copy_text':
      console.log('[mock] copy_text', String(args.text).slice(0, 60));
      return null;
    case 'shortcut_recording':
      return null;
    case 'panel_get_state':
      return clone(panel);
    case 'panel_close':
    case 'panel_open_settings':
    case 'panel_copy':
    case 'panel_replace':
    case 'panel_explain':
    case 'panel_resize':
      return null;
    case 'panel_action': {
      panel = {
        ...panel,
        phase: 'streaming',
        activeAction: snapshot.actions.find((item) => item.id === args.actionId) ?? null,
        resultText: '',
        error: '',
      };
      emit('panel:state', clone(panel));
      return clone(panel);
    }
    case 'panel_custom': {
      panel = {
        ...panel,
        phase: 'streaming',
        activeAction: {
          id: 'custom',
          name: 'Custom',
          instruction: String(args.instruction),
          kind: 'inline',
          isBuiltIn: false,
        },
        resultText: '',
        error: '',
      };
      emit('panel:state', clone(panel));
      return clone(panel);
    }
    case 'panel_stop': {
      panel = { ...panel, phase: 'choosing' };
      emit('panel:state', clone(panel));
      return clone(panel);
    }
    case 'panel_retry': {
      panel = { ...panel, phase: 'streaming', resultText: '', error: '' };
      emit('panel:state', clone(panel));
      return clone(panel);
    }
    case 'panel_option': {
      const index = Number(args.index);
      panel = {
        ...panel,
        selectedOption: index,
        finalText: panel.options[index] ?? panel.finalText,
      };
      emit('panel:state', clone(panel));
      return clone(panel);
    }
    case 'panel_refine': {
      panel = {
        ...panel,
        phase: 'streaming',
        resultText: '',
        options: [],
      };
      emit('panel:state', clone(panel));
      setTimeout(() => {
        panel = {
          ...panel,
          phase: 'done',
          resultText: 'Hi team, are we still on track for next week\u2019s launch?',
          finalText: 'Hi team, are we still on track for next week\u2019s launch?',
        };
        emit('panel:state', clone(panel));
      }, 700);
      return clone(panel);
    }
    case 'chat_get':
      return clone(chat);
    case 'chat_send': {
      chat.messages = [
        ...chat.messages,
        { id: `u${Date.now()}`, role: 'user', text: String(args.input), isStreaming: false, error: null },
      ];
      chat.isGenerating = true;
      emit('chat:update', clone(chat));
      return null;
    }
    case 'chat_stop': {
      chat.isGenerating = false;
      chat.messages = chat.messages.map((m) => ({ ...m, isStreaming: false }));
      emit('chat:update', clone(chat));
      return null;
    }
    case 'chat_retry':
      chat.isGenerating = true;
      emit('chat:update', clone(chat));
      return null;
    case 'chat_close':
      return null;
    default:
      console.warn('[mock] unhandled command', cmd, args);
      return null;
  }
}

(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
  metadata: {
    currentWindow: { label: windowMode },
    currentWebview: { label: windowMode },
  },
  transformCallback(cb: (message: unknown) => void, once = false) {
    const id = nextCallback++;
    callbacks.set(id, (message) => {
      if (once) callbacks.delete(id);
      cb(message);
    });
    return id;
  },
  unregisterCallback(id: number) {
    callbacks.delete(id);
  },
  convertFileSrc(path: string) {
    return path;
  },
  invoke,
};

if (windowMode === 'panel') {
  document.documentElement.dataset.window = 'panel';
} else if (windowMode.startsWith('chat-')) {
  document.documentElement.dataset.window = 'chat';
}

async function start() {
  if (windowMode === 'main' && route !== 'home') {
    history.replaceState(null, '', `#/${route}`);
  }
  const target = document.getElementById('app');
  if (!target) throw new Error('missing #app');
  mount(App, { target });
}

void start();
