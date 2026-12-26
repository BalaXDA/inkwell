// Typed wrappers around the Tauri commands and events.

import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppInfo,
  AppSnapshot,
  ChatSnapshot,
  PanelSnapshot,
  SaveOutcome,
  Settings,
} from './types';

export const api = {
  // App and settings
  getState: () => invoke<AppSnapshot>('get_state'),
  takePendingRoute: () => invoke<string | null>('take_pending_route'),
  saveSettings: (settings: Settings) => invoke<SaveOutcome>('save_settings', { settings }),
  saveApiKey: (key: string) => invoke<AppSnapshot>('save_api_key', { key }),
  removeApiKey: () => invoke<AppSnapshot>('remove_api_key'),
  refreshModels: () => invoke<AppSnapshot>('refresh_models'),
  refreshOllamaModels: (url?: string) =>
    invoke<AppSnapshot>('refresh_ollama_models', { url: url ?? null }),
  checkAccessibility: (prompt: boolean) => invoke<AppSnapshot>('check_accessibility', { prompt }),
  openAccessibilitySettings: () => invoke<void>('open_accessibility_settings'),
  setLaunchAtLogin: (enabled: boolean) =>
    invoke<AppSnapshot>('set_launch_at_login', { enabled }),
  dismissWelcome: () => invoke<AppSnapshot>('dismiss_welcome'),
  clearHistory: () => invoke<AppSnapshot>('clear_history'),
  runningApps: () => invoke<AppInfo[]>('running_apps'),
  openChat: () => invoke<void>('open_chat'),
  checkForUpdates: () => invoke<AppSnapshot>('check_for_updates'),
  copyText: (text: string) => invoke<void>('copy_text', { text }),
  openExternal: (url: string) => invoke<void>('open_external', { url }),
  shortcutRecording: (active: boolean) => invoke<void>('shortcut_recording', { active }),

  // Floating panel
  panelGetState: () => invoke<PanelSnapshot>('panel_get_state'),
  panelAction: (actionId: string) => invoke<PanelSnapshot>('panel_action', { actionId }),
  panelTranslate: (language: string) =>
    invoke<PanelSnapshot>('panel_translate', { language }),
  panelCustom: (instruction: string) =>
    invoke<PanelSnapshot>('panel_custom', { instruction }),
  panelRefine: (change: string) => invoke<PanelSnapshot>('panel_refine', { change }),
  panelStop: () => invoke<PanelSnapshot>('panel_stop'),
  panelRetry: () => invoke<PanelSnapshot>('panel_retry'),
  panelOption: (index: number) => invoke<PanelSnapshot>('panel_option', { index }),
  panelCopy: () => invoke<void>('panel_copy'),
  panelReplace: () => invoke<void>('panel_replace'),
  panelExplain: () => invoke<void>('panel_explain'),
  panelClose: () => invoke<void>('panel_close'),
  panelOpenSettings: () => invoke<void>('panel_open_settings'),
  panelResize: (height: number) => invoke<void>('panel_resize', { height }),

  // Chat
  chatGet: (chatId: string) => invoke<ChatSnapshot>('chat_get', { chatId }),
  chatSend: (chatId: string, input: string, displayText?: string) =>
    invoke<void>('chat_send', { chatId, input, displayText: displayText ?? null }),
  chatStop: (chatId: string) => invoke<void>('chat_stop', { chatId }),
  chatRetry: (chatId: string) => invoke<void>('chat_retry', { chatId }),
  chatClose: (chatId: string) => invoke<void>('chat_close', { chatId }),
};

export function onStateUpdate(handler: (state: AppSnapshot) => void): Promise<UnlistenFn> {
  return listen<AppSnapshot>('state:update', (event) => handler(event.payload));
}

export function onMainNavigate(handler: (route: string) => void): Promise<UnlistenFn> {
  return listen<string>('main:navigate', (event) => handler(event.payload));
}

export function onPanelState(handler: (state: PanelSnapshot) => void): Promise<UnlistenFn> {
  return listen<PanelSnapshot>('panel:state', (event) => handler(event.payload));
}

export function onChatUpdate(handler: (state: ChatSnapshot) => void): Promise<UnlistenFn> {
  return listen<ChatSnapshot>('chat:update', (event) => handler(event.payload));
}

export function currentWindowLabel(): string {
  try {
    const internals = (window as unknown as {
      __TAURI_INTERNALS__?: { metadata?: { currentWindow?: { label?: string } } };
    }).__TAURI_INTERNALS__;
    return internals?.metadata?.currentWindow?.label ?? 'main';
  } catch {
    return 'main';
  }
}
