<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import Logo from '../components/Logo.svelte';
  import { api } from '../lib/api';
  import { formatAccelerator } from '../lib/keys';
  import { app } from '../lib/store.svelte';
  import type { AppSnapshot } from '../lib/types';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  let busy = $state(false);
  let error = $state('');

  const isMac = $derived(snapshot.platform === 'macos');
  const shortcut = $derived(formatAccelerator(snapshot.settings.hotkeys.main, isMac) || 'your shortcut');
  const accessOk = $derived(!snapshot.accessibilitySupported || snapshot.accessible);
  const isOllama = $derived(snapshot.settings.provider === 'ollama');
  const modelReady = $derived(
    isOllama ? snapshot.settings.ollamaModel.trim() !== '' : snapshot.hasKey,
  );
  const chosenLabel = $derived(
    isOllama
      ? `Ollama · ${snapshot.settings.ollamaModel || 'no model chosen'}`
      : snapshot.hasKey
        ? `Google Gemini · ${snapshot.currentModel || 'ready'}`
        : 'No model chosen yet',
  );

  onMount(() => {
    // Accessibility changes happen in System Settings; refresh while the
    // welcome screen is open (on focus and once a second, like 1.6).
    let disposed = false;
    const refresh = () => {
      if (disposed || !snapshot.accessibilitySupported) return;
      api
        .checkAccessibility(false)
        .then((next) => {
          if (!disposed) app.apply(next);
        })
        .catch(() => {});
    };
    const timer = setInterval(refresh, 1200);
    window.addEventListener('focus', refresh);
    return () => {
      disposed = true;
      clearInterval(timer);
      window.removeEventListener('focus', refresh);
    };
  });

  async function grant() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      const next = await api.checkAccessibility(true);
      app.apply(next);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  async function finish() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      const next = await api.dismissWelcome();
      app.apply(next);
      app.navigate('home');
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  function openModels() {
    app.navigate('models');
  }
</script>

<div class="welcome">
  <div class="welcome-glow" aria-hidden="true"></div>
  <div class="welcome-card">
    <header class="w-head">
      <Logo size={46} />
      <div>
        <p class="eyebrow">Welcome to Inkwell</p>
        <h1>Writing help, wherever you write.</h1>
        <p class="lede">
          Three quick steps and you're ready. Inkwell lives in your {isMac ? 'menu bar' : 'system tray'}
          and works on the text you select in any app.
        </p>
      </div>
    </header>

    <ol class="steps">
      <li class="step" class:done={accessOk}>
        <span class="step-marker">
          {#if accessOk}
            <Icon name="check" size={16} stroke={2.4} />
          {:else}
            1
          {/if}
        </span>
        <div class="step-body">
          <div class="step-title-row">
            <h2>{snapshot.accessibilitySupported ? 'Allow Accessibility' : 'Ready to use'}</h2>
            {#if accessOk}
              <span class="badge success"><span class="dot"></span> Done</span>
            {/if}
          </div>
          {#if snapshot.accessibilitySupported}
            <p class="step-desc">Lets Inkwell read and replace the text you select.</p>
            {#if !snapshot.accessible}
              <div class="step-action">
                <button class="btn primary sm" onclick={grant} disabled={busy}>
                  {#if busy}<span class="spinner"></span>{/if}
                  Grant Access…
                </button>
                <span class="step-hint">
                  System Settings will open. Turn on Inkwell under Privacy &amp; Security →
                  Accessibility, then come back.
                </span>
              </div>
            {:else}
              <p class="step-ok"><Icon name="circle-check" size={14} /> Permission granted</p>
            {/if}
          {:else}
            <p class="step-desc">
              Inkwell reads and replaces selected text through the standard Windows clipboard.
              Nothing to set up.
            </p>
          {/if}
        </div>
      </li>

      <li class="step" class:done={modelReady}>
        <span class="step-marker">
          {#if modelReady}
            <Icon name="check" size={16} stroke={2.4} />
          {:else}
            2
          {/if}
        </span>
        <div class="step-body">
          <div class="step-title-row">
            <h2>Choose a model</h2>
            {#if modelReady}
              <span class="badge success"><span class="dot"></span> {chosenLabel}</span>
            {/if}
          </div>
          <p class="step-desc">
            Paste a free Gemini API key, or pick Ollama to stay on this {isMac ? 'Mac' : 'PC'}.
          </p>
          <div class="step-action">
            <button class="btn secondary sm" onclick={openModels}>
              <Icon name="cpu" size={14} /> Open Settings…
            </button>
            {#if !modelReady}
              <span class="step-hint">
                You can start with Gemini (free key) or a local model in Ollama.
              </span>
            {/if}
          </div>
        </div>
      </li>

      <li class="step">
        <span class="step-marker">3</span>
        <div class="step-body">
          <h2>Select text and press {shortcut}</h2>
          <p class="step-desc">With nothing selected, the same shortcut opens a chat.</p>
          <div class="shortcut-demo">
            <kbd class="kbd big">{shortcut}</kbd>
            <span class="demo-arrow"><Icon name="arrow-right" size={14} /></span>
            <span class="demo-text">Select text in Mail, Slack, Word, a browser — anywhere.</span>
          </div>
        </div>
      </li>
    </ol>

    {#if error}
      <p class="error-text welcome-error" role="alert"><Icon name="alert" size={14} /> {error}</p>
    {/if}

    <footer class="w-foot">
      <button class="btn ghost" onclick={finish} disabled={busy}>Skip for now</button>
      <button class="btn primary lg" onclick={finish} disabled={busy}>
        {#if busy}<span class="spinner"></span>{/if}
        Get Started <Icon name="arrow-right" size={15} />
      </button>
    </footer>
  </div>
  <p class="welcome-footnote">
    No telemetry. Text goes to your chosen model only when you ask.
  </p>
</div>

<style>
  .welcome {
    position: relative;
    height: 100%;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 16px;
    padding: 40px 24px;
    background: var(--bg);
    color: var(--text);
  }

  .welcome-glow {
    position: absolute;
    inset: 0;
    pointer-events: none;
    background:
      radial-gradient(60% 45% at 50% 0%, var(--primary-soft-strong) 0%, transparent 70%),
      radial-gradient(40% 30% at 85% 100%, var(--primary-soft) 0%, transparent 70%);
  }

  .welcome-card {
    position: relative;
    width: 100%;
    max-width: 620px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius-xl);
    padding: 30px 32px 24px;
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 22px;
    animation: fade-in 220ms ease;
  }

  .w-head {
    display: flex;
    align-items: flex-start;
    gap: 16px;
  }

  .eyebrow {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--primary);
    margin-bottom: 4px;
  }

  .w-head h1 {
    font-family: var(--font-display);
    font-size: 23px;
    font-weight: 680;
    letter-spacing: -0.02em;
    line-height: 1.2;
  }

  .lede {
    font-size: 13px;
    line-height: 1.55;
    color: var(--text-variant);
    margin-top: 7px;
  }

  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .step {
    display: flex;
    align-items: flex-start;
    gap: 13px;
    padding: 14px 15px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background: var(--bg-low);
    transition: border-color var(--speed) ease, background var(--speed) ease;
  }

  .step.done {
    border-color: transparent;
    background: var(--surface-high);
  }

  .step-marker {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: var(--primary-soft);
    border: 1px solid var(--primary-soft-strong);
    color: var(--primary);
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 700;
    flex-shrink: 0;
  }

  .step.done .step-marker {
    background: var(--success-soft);
    border-color: transparent;
    color: var(--success);
  }

  .step-body {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .step-title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .step h2 {
    font-family: var(--font-display);
    font-size: 14.5px;
    font-weight: 650;
    letter-spacing: -0.005em;
  }

  .step-desc {
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--text-variant);
  }

  .step-action {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
    flex-wrap: wrap;
  }

  .step-hint {
    font-size: 11.5px;
    color: var(--text-faint);
    line-height: 1.4;
    flex: 1 1 200px;
  }

  .step-ok {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    font-weight: 550;
    color: var(--success);
    margin-top: 2px;
  }

  .shortcut-demo {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 8px;
    padding: 9px 11px;
    border-radius: var(--radius-sm);
    background: var(--surface);
    border: 1px solid var(--border);
    flex-wrap: wrap;
  }

  .kbd.big {
    font-size: 13px;
    padding: 6px 9px;
    color: var(--primary);
    background: var(--primary-soft);
    border-color: transparent;
  }

  .demo-arrow {
    color: var(--text-faint);
    display: inline-flex;
  }

  .demo-text {
    font-size: 12px;
    color: var(--text-variant);
    flex: 1 1 180px;
  }

  .welcome-error {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .w-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-top: 4px;
  }

  .welcome-footnote {
    position: relative;
    font-size: 11.5px;
    color: var(--text-faint);
    text-align: center;
  }

  @media (max-width: 620px) {
    .welcome-card {
      padding: 22px 20px 18px;
    }
    .w-head {
      flex-direction: column;
      gap: 12px;
    }
  }
</style>
