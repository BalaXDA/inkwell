<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import Logo from '../components/Logo.svelte';
  import { app } from '../lib/store.svelte';
  import { api } from '../lib/api';
  import type { AppSnapshot } from '../lib/types';
  import AboutPage from './AboutPage.svelte';
  import ActionsPage from './ActionsPage.svelte';
  import CustomCommandsPage from './CustomCommandsPage.svelte';
  import HistoryPage from './HistoryPage.svelte';
  import HomePage from './HomePage.svelte';
  import ModelsPage from './ModelsPage.svelte';
  import SettingsPage from './SettingsPage.svelte';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  interface NavItem {
    route: string;
    label: string;
    icon: string;
  }

  const NAV: NavItem[] = [
    { route: 'home', label: 'Home', icon: 'home' },
    { route: 'actions', label: 'Actions', icon: 'bolt' },
    { route: 'custom', label: 'Custom Commands', icon: 'sparkles' },
    { route: 'history', label: 'History', icon: 'history' },
    { route: 'models', label: 'AI Models', icon: 'cpu' },
    { route: 'settings', label: 'Settings', icon: 'settings' },
  ];

  const isMac = $derived(snapshot.platform === 'macos');
  const isOllama = $derived(snapshot.settings.provider === 'ollama');
  const providerName = $derived(isOllama ? 'Ollama' : 'Google Gemini');
  const ready = $derived(isOllama ? snapshot.settings.ollamaModel.trim() !== '' : snapshot.hasKey);
  const statusLabel = $derived(
    ready ? snapshot.currentModel || (isOllama ? 'Local' : 'Ready') : 'Needs setup',
  );

  function badgeFor(route: string): string {
    if (route === 'custom') {
      const count = snapshot.settings.customCommands.length;
      return count > 0 ? String(count) : '';
    }
    if (route === 'history') {
      const count = snapshot.history.length;
      return snapshot.settings.historyEnabled && count > 0 ? String(count) : '';
    }
    return '';
  }

  async function openChat() {
    try {
      await api.openChat();
    } catch (error) {
      app.toast(String(error));
    }
  }
</script>

<div class="shell" class:mac={isMac}>
  <aside class="sidebar" class:mac={isMac}>
    {#if isMac}
      <div class="traffic-space" data-tauri-drag-region></div>
    {/if}
    <div class="brand" data-tauri-drag-region>
      <Logo size={30} />
      <span class="brand-name" data-tauri-drag-region>Inkwell</span>
      <span class="version-pill" title={`Inkwell ${snapshot.version}`}>v{snapshot.version}</span>
    </div>

    <nav class="nav" aria-label="Main">
      {#each NAV as item (item.route)}
        <button
          class="nav-item"
          class:active={app.route === item.route}
          aria-current={app.route === item.route ? 'page' : undefined}
          onclick={() => app.navigate(item.route)}
        >
          <Icon name={item.icon} size={17} />
          <span class="nav-label">{item.label}</span>
          {#if badgeFor(item.route)}
            <span class="nav-badge">{badgeFor(item.route)}</span>
          {/if}
        </button>
      {/each}
    </nav>

    <div class="sidebar-spacer"></div>

    <div class="sidebar-bottom">
      <button class="chat-btn" onclick={openChat} title="Open a new chat window">
        <span class="chat-btn-ico"><Icon name="message-square" size={15} /></span>
        <span class="chat-btn-text">
          <span class="chat-btn-title">Quick Chat</span>
          <span class="chat-btn-sub">Open a blank chat</span>
        </span>
        <Icon name="arrow-right" size={14} />
      </button>

      <button
        class="nav-item about-item"
        class:active={app.route === 'about'}
        onclick={() => app.navigate('about')}
      >
        <Icon name="info" size={16} />
        <span class="nav-label">About &amp; Updates</span>
      </button>

      <button class="provider-card" onclick={() => app.navigate('models')} title="Manage AI models">
        <span class="provider-dot" class:off={!ready}></span>
        <span class="provider-info">
          <span class="provider-name">{providerName}</span>
          <span class="provider-model">{statusLabel}</span>
        </span>
        <span class="provider-state" class:off={!ready}>{ready ? 'Ready' : 'Setup'}</span>
      </button>
    </div>
  </aside>

  <main class="content">
    {#key app.route}
      <div class="view">
        {#if app.route === 'home'}
          <HomePage {snapshot} />
        {:else if app.route === 'actions'}
          <ActionsPage {snapshot} />
        {:else if app.route === 'custom'}
          <CustomCommandsPage {snapshot} />
        {:else if app.route === 'history'}
          <HistoryPage {snapshot} />
        {:else if app.route === 'models'}
          <ModelsPage {snapshot} />
        {:else if app.route === 'settings'}
          <SettingsPage {snapshot} />
        {:else if app.route === 'about'}
          <AboutPage {snapshot} />
        {:else}
          <HomePage {snapshot} />
        {/if}
      </div>
    {/key}
  </main>
</div>

<style>
  .shell {
    height: 100%;
    display: flex;
    background: var(--bg);
    color: var(--text);
    overflow: hidden;
  }

  .sidebar {
    width: var(--sidebar-width);
    flex-shrink: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--bg-low);
    border-right: 1px solid var(--border);
    padding: 14px 10px 10px;
    user-select: none;
  }

  .sidebar.mac {
    padding-top: 0;
  }

  .traffic-space {
    height: 30px;
    flex-shrink: 0;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 4px 8px 14px;
    min-height: 42px;
  }

  .brand-name {
    font-family: var(--font-display);
    font-size: 17px;
    font-weight: 680;
    letter-spacing: -0.015em;
    color: var(--text);
    flex: 1 1 auto;
    min-width: 0;
  }

  .version-pill {
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-variant);
    background: var(--surface-high);
    border: 1px solid var(--border);
    padding: 2px 7px;
    border-radius: 999px;
    white-space: nowrap;
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 36px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    color: var(--text-variant);
    font-size: 13px;
    font-weight: 550;
    text-align: left;
    transition: background var(--speed) ease, color var(--speed) ease;
    position: relative;
  }

  .nav-item:hover {
    background: var(--surface-high);
    color: var(--text);
  }

  .nav-item.active {
    background: var(--primary-soft-strong);
    color: var(--text);
    font-weight: 600;
  }

  .nav-item.active :global(svg) {
    color: var(--primary);
  }

  .nav-label {
    flex: 1 1 auto;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .nav-badge {
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-variant);
    background: var(--surface-high);
    border-radius: 999px;
    padding: 2px 6px;
    min-width: 20px;
    text-align: center;
  }

  .nav-item.active .nav-badge {
    background: var(--primary-soft-strong);
    color: var(--primary);
  }

  .sidebar-spacer {
    flex: 1 1 auto;
    min-height: 16px;
  }

  .sidebar-bottom {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
  }

  .chat-btn {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 9px 10px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--text-variant);
    text-align: left;
    transition: border-color var(--speed) ease, background var(--speed) ease, color var(--speed) ease;
  }

  .chat-btn:hover {
    border-color: var(--primary);
    background: var(--surface-high);
    color: var(--text);
  }

  .chat-btn-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: 8px;
    background: var(--primary-soft);
    color: var(--primary);
    flex-shrink: 0;
  }

  .chat-btn-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    flex: 1 1 auto;
    min-width: 0;
  }

  .chat-btn-title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text);
  }

  .chat-btn-sub {
    font-size: 10.5px;
    color: var(--text-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .about-item {
    height: 32px;
    font-size: 12.5px;
  }

  .provider-card {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 10px 11px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface);
    text-align: left;
    transition: border-color var(--speed) ease, background var(--speed) ease;
    margin-top: 2px;
  }

  .provider-card:hover {
    border-color: var(--border-strong);
    background: var(--surface-high);
  }

  .provider-dot {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: var(--success);
    flex-shrink: 0;
    box-shadow: 0 0 0 3px var(--success-soft);
  }

  .provider-dot.off {
    background: var(--warning);
    box-shadow: 0 0 0 3px var(--warning-soft);
  }

  .provider-info {
    display: flex;
    flex-direction: column;
    gap: 1px;
    flex: 1 1 auto;
    min-width: 0;
  }

  .provider-name {
    font-size: 12px;
    font-weight: 600;
    color: var(--text);
    line-height: 1.3;
  }

  .provider-model {
    font-size: 11px;
    color: var(--text-variant);
    line-height: 1.3;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .provider-state {
    font-size: 11px;
    font-weight: 650;
    color: var(--success);
    flex-shrink: 0;
  }

  .provider-state.off {
    color: var(--warning);
  }

  .content {
    flex: 1 1 auto;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg);
  }

  .view {
    flex: 1 1 auto;
    min-height: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    animation: view-in 150ms ease;
  }

  @keyframes view-in {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  @media (max-width: 760px) {
    .sidebar {
      width: 196px;
    }
    .chat-btn-sub {
      display: none;
    }
  }
</style>
