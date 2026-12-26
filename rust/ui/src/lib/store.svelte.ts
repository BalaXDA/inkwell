// Shared reactive state for the main window. Each Tauri window has its own
// JS context, so the panel and chat windows keep their own local state.

import { api, onMainNavigate, onStateUpdate } from './api';
import type { AppSnapshot, SaveOutcome, Settings } from './types';

export const ROUTES = [
  'home',
  'actions',
  'custom',
  'history',
  'models',
  'settings',
  'about',
  'welcome',
] as const;

export type Route = (typeof ROUTES)[number];

function parseRoute(hash: string): Route {
  const clean = hash.replace(/^#\/?/, '').split('?')[0];
  return (ROUTES as readonly string[]).includes(clean) ? (clean as Route) : 'home';
}

let toastId = 0;

class AppStore {
  snapshot = $state<AppSnapshot | null>(null);
  /// Sets the active settings page section when arriving from a shortcut.
  section = $state<string>('');
  route = $state<Route>(parseRoute(typeof location !== 'undefined' ? location.hash : ''));
  systemDark = $state<boolean>(
    typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches,
  );
  toasts = $state<{ id: number; text: string }[]>([]);

  get isMac(): boolean {
    return this.snapshot?.platform === 'macos';
  }

  get isDark(): boolean {
    const appearance = this.snapshot?.settings.appearance ?? 'system';
    if (appearance === 'dark') return true;
    if (appearance === 'light') return false;
    return this.systemDark;
  }

  apply(snapshot: AppSnapshot) {
    this.snapshot = snapshot;
  }

  toast(text: string) {
    const id = (toastId += 1);
    this.toasts = [...this.toasts.slice(-2), { id, text }];
    setTimeout(() => {
      this.toasts = this.toasts.filter((toast) => toast.id !== id);
    }, 2400);
  }

  /// Navigates to a top-level route. `section` optionally opens a specific
  /// card inside Settings.
  navigate(route: string, section = '') {
    const next = parseRoute(`#/${route}`);
    this.section = section;
    if (this.route === next) {
      if (section) this.section = section;
    } else {
      this.route = next;
    }
    const hash = `#/${next}`;
    if (location.hash !== hash) {
      history.replaceState(null, '', hash);
    }
  }

  async initMain() {
    const apply = (snapshot: AppSnapshot) => this.apply(snapshot);
    try {
      apply(await api.getState());
    } catch (error) {
      this.toast(String(error));
    }

    const media = window.matchMedia('(prefers-color-scheme: dark)');
    media.addEventListener('change', (event) => {
      this.systemDark = event.matches;
    });

    window.addEventListener('hashchange', () => {
      const next = parseRoute(location.hash);
      if (next !== this.route) this.route = next;
    });

    // Links rendered inside Markdown open in the default browser.
    document.addEventListener('click', (event) => {
      const target = event.target as HTMLElement | null;
      const anchor = target?.closest?.('a[data-external]') as HTMLAnchorElement | null;
      if (!anchor) return;
      event.preventDefault();
      const url = anchor.getAttribute('href') ?? '';
      api.openExternal(url).catch(() => {});
    });

    onStateUpdate(apply);
    onMainNavigate((route) => {
      this.navigate(route);
      api.takePendingRoute().catch(() => {});
    });

    try {
      const pending = await api.takePendingRoute();
      if (pending) this.navigate(pending);
    } catch {
      // No pending route: stay on the hash route (Home by default).
    }
  }

  /// Sends a settings mutation to the backend and applies the result.
  /// Returns the full outcome so callers can show shortcut errors inline.
  async save(
    mutate: (draft: Settings) => void,
    options: { quiet?: boolean } = {},
  ): Promise<SaveOutcome | null> {
    if (!this.snapshot) return null;
    const draft = JSON.parse(JSON.stringify(this.snapshot.settings)) as Settings;
    mutate(draft);
    try {
      const outcome = await api.saveSettings(draft);
      this.apply(outcome.state);
      return outcome;
    } catch (error) {
      if (!options.quiet) this.toast(String(error));
      return null;
    }
  }

  /// Saves a settings mutation and toasts any shortcut problem it caused.
  async saveQuiet(mutate: (draft: Settings) => void): Promise<SaveOutcome | null> {
    const outcome = await this.save(mutate);
    if (outcome?.shortcutError) this.toast(outcome.shortcutError);
    return outcome;
  }
}

export const app = new AppStore();
