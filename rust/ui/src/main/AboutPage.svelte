<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import Logo from '../components/Logo.svelte';
  import Toggle from '../components/Toggle.svelte';
  import { api } from '../lib/api';
  import { app } from '../lib/store.svelte';
  import type { AppSnapshot } from '../lib/types';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  let checking = $state(false);
  let error = $state('');

  const isMac = $derived(snapshot.platform === 'macos');
  const update = $derived(snapshot.update);
  const platformLabel = $derived(
    isMac
      ? 'macOS'
      : snapshot.platform === 'windows'
        ? 'Windows'
        : snapshot.platform || 'Desktop',
  );

  async function check(manual = true) {
    if (checking) return;
    if (manual) {
      checking = true;
      error = '';
    }
    try {
      const next = await api.checkForUpdates();
      app.apply(next);
    } catch (err) {
      error = String(err);
    } finally {
      checking = false;
    }
  }

  async function download() {
    await open(update.page || 'https://github.com/BalaXDA/inkwell/releases');
  }

  async function open(url: string) {
    try {
      await api.openExternal(url);
    } catch (err) {
      app.toast(String(err));
    }
  }

  async function setAutoUpdate(enabled: boolean) {
    await app.save((draft) => {
      draft.autoUpdateCheck = enabled;
    });
  }
</script>

<div class="page">
  <div class="page-inner about-inner">
    <section class="hero-card">
      <Logo size={68} />
      <div class="hero-text">
        <h1>Inkwell</h1>
        <p class="version">Version {snapshot.version} · {platformLabel}</p>
        <p class="tagline">AI writing help in any app.</p>
      </div>
    </section>

    <section class="group">
      <h2 class="section-label">Updates</h2>
      <div class="card-list">
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Check for updates</span>
            <span class="setting-desc">
              {#if checking || update.status === 'checking'}
                Asking GitHub for the latest release…
              {:else if error}
                {error}
              {:else if update.message}
                {update.message}
              {:else}
                See whether a newer version of Inkwell is available.
              {/if}
            </span>
          </div>
          <div class="setting-control">
            {#if update.status === 'available'}
              <button class="btn primary sm" onclick={download}>
                <Icon name="download" size={14} /> Download {update.version}
              </button>
            {/if}
            <button class="btn secondary sm" onclick={() => check()} disabled={checking}>
              {#if checking || update.status === 'checking'}
                <span class="spinner"></span> Checking…
              {:else}
                <Icon name="refresh" size={13} /> Check for Updates
              {/if}
            </button>
          </div>
        </div>
        {#if update.status === 'error'}
          <div class="setting-row message-row">
            <p class="error-text" role="alert">
              <Icon name="alert" size={13} /> Couldn't reach GitHub. Check your connection and try
              again.
            </p>
          </div>
        {:else if update.status === 'up_to_date'}
          <div class="setting-row message-row ok-row">
            <p class="ok-text"><Icon name="check" size={13} /> You're on the latest version.</p>
          </div>
        {/if}
        <div class="setting-row">
          <div class="setting-info">
            <span class="setting-title">Check automatically once a day</span>
            <span class="setting-desc">
              Inkwell asks GitHub for the latest version in the background and tells you when an
              update is ready. None of your text is sent.
            </span>
          </div>
          <div class="setting-control">
            <Toggle
              checked={snapshot.settings.autoUpdateCheck}
              label="Check automatically once a day"
              onchange={setAutoUpdate}
            />
          </div>
        </div>
      </div>
    </section>

    <section class="group">
      <h2 class="section-label">Links</h2>
      <div class="card-list">
        <button class="link-row-btn" onclick={() => open('https://github.com/BalaXDA/inkwell')}>
          <span class="link-ico"><Icon name="external" size={15} /></span>
          <span class="link-info">
            <span class="setting-title">GitHub</span>
            <span class="setting-desc">Source code, issues and release history.</span>
          </span>
          <Icon name="chevron-right" size={16} />
        </button>
        <button
          class="link-row-btn"
          onclick={() => open('https://github.com/BalaXDA/inkwell/releases')}
        >
          <span class="link-ico"><Icon name="file-text" size={15} /></span>
          <span class="link-info">
            <span class="setting-title">Release notes</span>
            <span class="setting-desc">What changed in each version, and older downloads.</span>
          </span>
          <Icon name="chevron-right" size={16} />
        </button>
        <button
          class="link-row-btn"
          onclick={() => open('https://github.com/BalaXDA/inkwell/issues/new')}
        >
          <span class="link-ico"><Icon name="message-square" size={15} /></span>
          <span class="link-info">
            <span class="setting-title">Report a problem</span>
            <span class="setting-desc">Tell us what went wrong or suggest an improvement.</span>
          </span>
          <Icon name="chevron-right" size={16} />
        </button>
      </div>
    </section>

    <section class="group">
      <h2 class="section-label">Privacy and license</h2>
      <div class="card privacy-card">
        <div class="privacy-line">
          <span class="privacy-ico"><Icon name="shield" size={16} /></span>
          <p>
            No telemetry. Text goes to your chosen model only when you ask. The update check asks
            GitHub for the latest version and sends none of your text.
          </p>
        </div>
        <hr class="divider" />
        <div class="license-line">
          <span>MIT License · © 2026 BalaXDA</span>
          <span class="built-with">Rust + Tauri · {platformLabel}</span>
        </div>
      </div>
    </section>
  </div>
</div>

<style>
  .about-inner {
    max-width: 760px;
  }

  .hero-card {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 26px 28px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background:
      radial-gradient(120% 160% at 100% 0%, var(--primary-soft-strong) 0%, transparent 55%),
      var(--surface);
  }

  .hero-text h1 {
    font-family: var(--font-display);
    font-size: 27px;
    font-weight: 680;
    letter-spacing: -0.02em;
    line-height: 1.15;
  }

  .version {
    font-size: 12.5px;
    color: var(--text-variant);
    margin-top: 4px;
  }

  .tagline {
    font-size: 13.5px;
    color: var(--text);
    margin-top: 8px;
  }

  .message-row {
    padding-top: 10px;
    padding-bottom: 10px;
    background: var(--error-soft);
  }

  .message-row.ok-row {
    background: var(--success-soft);
  }

  .message-row p {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }

  .link-row-btn {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 13px 18px;
    text-align: left;
    border-bottom: 1px solid var(--border);
    color: var(--text-variant);
    transition: background var(--speed) ease;
  }

  .link-row-btn:last-child {
    border-bottom: none;
  }

  .link-row-btn:hover {
    background: var(--surface-high);
    color: var(--text);
  }

  .link-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    background: var(--surface-high);
    color: var(--primary);
    flex-shrink: 0;
  }

  .link-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1 1 auto;
    min-width: 0;
  }

  .privacy-card {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .privacy-line {
    display: flex;
    align-items: flex-start;
    gap: 11px;
  }

  .privacy-line p {
    font-size: 13px;
    line-height: 1.55;
    color: var(--text);
  }

  .privacy-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    background: var(--primary-soft);
    color: var(--primary);
    flex-shrink: 0;
  }

  .license-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 12px;
    color: var(--text-variant);
    flex-wrap: wrap;
  }

  .built-with {
    color: var(--text-faint);
  }
</style>
