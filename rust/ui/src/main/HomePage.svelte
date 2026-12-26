<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import Logo from '../components/Logo.svelte';
  import { actionIcon } from '../lib/actionIcons';
  import { formatAccelerator } from '../lib/keys';
  import { app } from '../lib/store.svelte';
  import { snippet, timeAgo } from '../lib/format';
  import type { AppSnapshot } from '../lib/types';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  const QUICK_IDS = ['builtin.proofread', 'builtin.rewrite', 'builtin.concise', 'builtin.friendly'];

  const isMac = $derived(snapshot.platform === 'macos');
  const isOllama = $derived(snapshot.settings.provider === 'ollama');
  const mainShortcut = $derived(
    formatAccelerator(snapshot.settings.hotkeys.main, isMac) || 'Not set',
  );
  const mainRefused = $derived(snapshot.refusedShortcuts.includes('main'));
  const quickActions = $derived(
    snapshot.actions.filter((action) => QUICK_IDS.includes(action.id)),
  );
  const assignedCount = $derived(
    snapshot.actions.filter((action) => Boolean(snapshot.settings.hotkeys[action.id])).length,
  );

  const modelReady = $derived(
    isOllama ? snapshot.settings.ollamaModel.trim() !== '' : snapshot.hasKey,
  );
  const accessOk = $derived(!snapshot.accessibilitySupported || snapshot.accessible);
  const recent = $derived(snapshot.history.slice(0, 4));

  function shortcutFor(id: string): string {
    return formatAccelerator(snapshot.settings.hotkeys[id], isMac);
  }
</script>

<div class="page">
  <div class="page-inner">
    <div class="page-head">
      <div>
        <h1 class="page-title">Ready when you are</h1>
        <p class="page-sub">
          Select text in any app and press your shortcut to proofread, rewrite, summarize, or
          translate it — without leaving what you're doing.
        </p>
      </div>
    </div>

    <section class="hero">
      <div class="hero-main">
        <span class="hero-label">Global shortcut</span>
        <div class="hero-key">{mainShortcut}</div>
        <p class="hero-desc">
          Select text, then press the shortcut to open the panel. With nothing selected, it opens a
          chat.
        </p>
        <div class="row wrap">
          <button class="btn primary" onclick={() => app.navigate('settings', 'shortcut')}>
            <Icon name="keyboard" size={15} /> Change shortcut
          </button>
          <button class="btn secondary" onclick={() => app.navigate('actions')}>
            <Icon name="bolt" size={15} /> {assignedCount > 0
              ? `${assignedCount} action shortcut${assignedCount === 1 ? '' : 's'} set`
              : 'Set action shortcuts'}
          </button>
        </div>
      </div>
      <div class="hero-side">
        {#if mainRefused}
          <span class="badge warning"><Icon name="alert" size={12} /> Unavailable</span>
          <p class="hero-note">Your system didn't accept this shortcut. Choose another in Settings.</p>
        {:else}
          <span class="badge success"><span class="dot"></span> Active</span>
          <p class="hero-note">
            Working in {isMac ? 'macOS' : 'Windows'} on Inkwell {snapshot.version}
          </p>
        {/if}
      </div>
    </section>

    <div class="status-grid">
      <article class="status-card">
        <div class="status-head">
          <span class="status-icon"><Icon name="cpu" size={17} /></span>
          <span class="badge" class:success={modelReady} class:warning={!modelReady}>
            <span class="dot" class:off={!modelReady}></span>
            {modelReady ? 'Ready' : 'Needs setup'}
          </span>
        </div>
        <h3>{isOllama ? 'Ollama' : 'Google Gemini'}</h3>
        <p class="status-value">{modelReady ? snapshot.currentModel : isOllama ? 'No model chosen' : 'No API key yet'}</p>
        <p class="status-desc">
          {#if isOllama}
            Running locally{snapshot.settings.ollamaUrl ? ` at ${snapshot.settings.ollamaUrl}` : ''}.
          {:else if snapshot.hasKey}
            Model in use{snapshot.modelStatus ? ` · ${snapshot.modelStatus}` : ''}.
          {:else}
            Add your free Gemini API key to start writing.
          {/if}
        </p>
        <button class="link-btn card-link" onclick={() => app.navigate('models')}>
          Manage models <Icon name="arrow-right" size={13} />
        </button>
      </article>

      <article class="status-card">
        <div class="status-head">
          <span class="status-icon"><Icon name="shield" size={17} /></span>
          <span class="badge" class:success={accessOk} class:warning={!accessOk}>
            <span class="dot" class:off={!accessOk}></span>
            {snapshot.accessibilitySupported ? (accessOk ? 'Granted' : 'Not granted') : 'Not required'}
          </span>
        </div>
        <h3>Access to your apps</h3>
        <p class="status-value">
          {snapshot.accessibilitySupported
            ? snapshot.accessible
              ? 'Accessibility is on'
              : 'Permission needed'
            : 'System clipboard ready'}
        </p>
        <p class="status-desc">
          {#if snapshot.accessibilitySupported}
            Lets Inkwell read and replace the text you select in other apps.
          {:else}
            Inkwell reads and replaces text through the standard Windows clipboard.
          {/if}
        </p>
        {#if snapshot.accessibilitySupported && !snapshot.accessible}
          <button class="link-btn card-link" onclick={() => app.navigate('settings', 'accessibility')}>
            Open setup <Icon name="arrow-right" size={13} />
          </button>
        {:else}
          <button class="link-btn card-link" onclick={() => app.navigate('settings')}>
            View settings <Icon name="arrow-right" size={13} />
          </button>
        {/if}
      </article>

      <article class="status-card">
        <div class="status-head">
          <span class="status-icon"><Icon name="history" size={17} /></span>
          <span class="badge" class:success={snapshot.settings.historyEnabled}>
            <span class="dot" class:off={!snapshot.settings.historyEnabled}></span>
            {snapshot.settings.historyEnabled ? 'On' : 'Off'}
          </span>
        </div>
        <h3>Recent results</h3>
        <p class="status-value">
          {#if snapshot.settings.historyEnabled}
            {snapshot.history.length} saved {snapshot.history.length === 1 ? 'entry' : 'entries'}
          {:else}
            History is off
          {/if}
        </p>
        <p class="status-desc">
          {#if snapshot.settings.historyEnabled}
            Stored only on this computer, up to 50 recent results.
          {:else}
            Turn it on to keep your last 50 results on this computer.
          {/if}
        </p>
        <button class="link-btn card-link" onclick={() => app.navigate('history')}>
          {snapshot.settings.historyEnabled ? 'View history' : 'History settings'}
          <Icon name="arrow-right" size={13} />
        </button>
      </article>
    </div>

    <section class="group">
      <div class="row between">
        <h2 class="section-heading">Quick actions</h2>
        <button class="link-btn" onclick={() => app.navigate('actions')}>
          All actions <Icon name="arrow-right" size={13} />
        </button>
      </div>
      <div class="quick-grid">
        {#each quickActions as action (action.id)}
          <div class="quick-card">
            <span class="quick-icon"><Icon name={actionIcon(action)} size={16} /></span>
            <div class="quick-info">
              <span class="quick-name">{action.name}</span>
              <span class="quick-desc">{snippet(action.instruction.replace(/^[^:]*:\s*/, ''), 64)}</span>
            </div>
            {#if shortcutFor(action.id)}
              <kbd class="kbd">{shortcutFor(action.id)}</kbd>
            {/if}
          </div>
        {/each}
      </div>
    </section>

    <section class="group">
      <div class="row between">
        <h2 class="section-heading">Recent results</h2>
        {#if snapshot.settings.historyEnabled && snapshot.history.length > 0}
          <button class="link-btn" onclick={() => app.navigate('history')}>
            View all <Icon name="arrow-right" size={13} />
          </button>
        {/if}
      </div>
      {#if !snapshot.settings.historyEnabled}
        <div class="card pad empty-history">
          <div class="empty-history-icon"><Logo size={28} /></div>
          <div class="grow">
            <p class="empty-history-title">Keep a short local history</p>
            <p class="setting-desc">
              When on, Inkwell saves up to 50 recent results on this computer so you can copy them
              again later. Nothing is uploaded.
            </p>
          </div>
          <button class="btn secondary sm" onclick={() => app.navigate('settings', 'history')}>
            Turn on
          </button>
        </div>
      {:else if recent.length === 0}
        <div class="card empty-note">
          Nothing saved yet. Run an action from the panel and its result will appear here.
        </div>
      {:else}
        <div class="recent-list">
          {#each recent as entry (entry.id || `${entry.date}-${entry.action}`)}
            <div class="recent-row">
              <div class="recent-top">
                <span class="recent-action">{entry.action}</span>
                <span class="recent-time" title={new Date(entry.date).toLocaleString()}>
                  {timeAgo(entry.date)}
                </span>
              </div>
              <p class="recent-text">“{snippet(entry.result, 170)}”</p>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  </div>
</div>

<style>
  .hero {
    position: relative;
    display: flex;
    align-items: stretch;
    justify-content: space-between;
    gap: 24px;
    padding: 24px 26px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background:
      radial-gradient(120% 140% at 100% 0%, var(--primary-soft-strong) 0%, transparent 55%),
      var(--surface);
    overflow: hidden;
  }

  .hero-main {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 9px;
    min-width: 0;
  }

  .hero-label {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--primary);
  }

  .hero-key {
    font-family: var(--font-display);
    font-size: 34px;
    font-weight: 680;
    letter-spacing: -0.01em;
    line-height: 1.15;
    color: var(--text);
  }

  .hero-desc {
    font-size: 13px;
    color: var(--text-variant);
    line-height: 1.5;
    max-width: 430px;
    margin-bottom: 6px;
  }

  .hero-side {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    justify-content: flex-start;
    gap: 8px;
    flex-shrink: 0;
    max-width: 190px;
    text-align: right;
  }

  .hero-note {
    font-size: 12px;
    color: var(--text-faint);
    line-height: 1.45;
  }

  .status-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }

  .status-card {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 16px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background: var(--surface);
    min-width: 0;
  }

  .status-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 6px;
  }

  .status-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    background: var(--primary-soft);
    color: var(--primary);
    flex-shrink: 0;
  }

  .status-card h3 {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-variant);
    letter-spacing: 0.01em;
  }

  .status-value {
    font-family: var(--font-display);
    font-size: 15px;
    font-weight: 650;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .status-desc {
    font-size: 12px;
    color: var(--text-variant);
    line-height: 1.45;
    min-height: 35px;
  }

  .card-link {
    margin-top: 8px;
    font-size: 12.5px;
    align-self: flex-start;
  }

  .section-heading {
    font-family: var(--font-display);
    font-size: 15px;
    font-weight: 650;
    letter-spacing: -0.01em;
  }

  .quick-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 9px;
  }

  .quick-card {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 11px 13px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface);
    min-width: 0;
  }

  .quick-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    background: var(--surface-high);
    color: var(--primary);
    flex-shrink: 0;
  }

  .quick-info {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    flex: 1 1 auto;
  }

  .quick-name {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
  }

  .quick-desc {
    font-size: 11.5px;
    color: var(--text-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .empty-history {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .empty-history-title {
    font-size: 13.5px;
    font-weight: 600;
    margin-bottom: 2px;
  }

  .recent-list {
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background: var(--surface);
    overflow: hidden;
  }

  .recent-row {
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .recent-row:last-child {
    border-bottom: none;
  }

  .recent-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }

  .recent-action {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--text);
  }

  .recent-time {
    font-size: 11.5px;
    color: var(--text-faint);
    flex-shrink: 0;
  }

  .recent-text {
    font-size: 12.5px;
    color: var(--text-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  @media (max-width: 900px) {
    .status-grid {
      grid-template-columns: 1fr;
    }
    .hero {
      flex-direction: column;
    }
    .hero-side {
      align-items: flex-start;
      text-align: left;
      max-width: none;
    }
  }
</style>
