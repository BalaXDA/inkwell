// Wire types mirroring the Rust snapshots (all camelCase).

export type ActionKind = 'inline' | 'summary';

export interface WritingAction {
  id: string;
  name: string;
  instruction: string;
  kind: ActionKind;
  isBuiltIn: boolean;
}

export interface AppTone {
  appId: string;
  appName: string;
  tone: string;
}

export interface HistoryEntry {
  id: string;
  date: number;
  action: string;
  original: string;
  result: string;
}

export interface Settings {
  provider: 'gemini' | 'ollama' | string;
  modelChoice: string;
  autoModel: string;
  ollamaUrl: string;
  ollamaModel: string;
  keepFormatting: boolean;
  historyEnabled: boolean;
  autoUpdateCheck: boolean;
  lastUpdateCheck: number | null;
  notifiedVersion: string;
  hotkeys: Record<string, string>;
  appTones: AppTone[];
  dictionaryText: string;
  translationLanguage: string;
  customCommands: WritingAction[];
  appearance: 'system' | 'light' | 'dark' | string;
  welcomeDismissed: boolean;
  launchAtLogin: boolean;
}

export interface UpdateInfo {
  status: '' | 'checking' | 'available' | 'up_to_date' | 'error' | string;
  version: string;
  page: string;
  message: string;
}

export interface AppSnapshot {
  version: string;
  platform: 'macos' | 'windows' | 'other' | string;
  keyStorageName: string;
  settings: Settings;
  actions: WritingAction[];
  hasKey: boolean;
  models: string[];
  modelStatus: string;
  ollamaModels: string[];
  ollamaStatus: string;
  accessible: boolean;
  accessibilitySupported: boolean;
  refusedShortcuts: string[];
  history: HistoryEntry[];
  canUndo: boolean;
  update: UpdateInfo;
  translationLanguages: string[];
  currentModel: string;
  providerLabel: string;
}

export interface SaveOutcome {
  state: AppSnapshot;
  shortcutError: string;
}

export type PanelPhase = 'idle' | 'choosing' | 'streaming' | 'done' | 'failed';

export interface PanelSnapshot {
  phase: PanelPhase;
  selection: string;
  snippet: string;
  actions: WritingAction[];
  activeAction: WritingAction | null;
  resultText: string;
  finalText: string;
  options: string[];
  selectedOption: number;
  error: string;
  needsSettings: boolean;
  providerLabel: string;
  appName: string;
}

export interface ChatMessageView {
  id: string;
  role: 'user' | 'assistant' | string;
  text: string;
  isStreaming: boolean;
  error: string | null;
}

export interface ChatSnapshot {
  id: string;
  title: string;
  kind: 'chat' | 'summary' | 'explain' | string;
  messages: ChatMessageView[];
  isGenerating: boolean;
  providerLabel: string;
}

export interface AppInfo {
  appId: string;
  appName: string;
}

export const REPO_URL = 'https://github.com/BalaXDA/inkwell';
export const RELEASES_URL = `${REPO_URL}/releases`;
export const ISSUES_URL = `${REPO_URL}/issues/new`;
export const AI_STUDIO_URL = 'https://aistudio.google.com/apikey';
export const OLLAMA_URL = 'https://ollama.com/download';
