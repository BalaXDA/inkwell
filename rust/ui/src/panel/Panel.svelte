<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import Logo from '../components/Logo.svelte';
  import { api, onPanelState, onStateUpdate } from '../lib/api';
  import { actionIcon } from '../lib/actionIcons';
  import { diffWords, snippet, wordCount } from '../lib/format';
  import { enterHint, escapeHint, formatAccelerator } from '../lib/keys';
  import type { PanelSnapshot, WritingAction } from '../lib/types';

  let snapshot = $state<PanelSnapshot | null>(null);
  let hotkeys = $state<Record<string, string>>({});
  let isMac = $state(false);

  let prompt = $state('');
  let refine = $state('');
  let moreOpen = $state(false);
  let tab = $state<'result' | 'changes'>('result');
  let copied = $state(false);
  let commandError = $state('');
  let sending = $state(false);

  let panelEl = $state<HTMLElement | null>(null);
  let promptInput = $state<HTMLInputElement | null>(null);
  let refineInput = $state<HTMLInputElement | null>(null);
  let resultEl = $state<HTMLDivElement | null>(null);
  let copyTimer: ReturnType<typeof setTimeout> | undefined;

  const QUICK_IDS = ['builtin.proofread', 'builtin.rewrite', 'builtin.concise', 'builtin.friendly'];

  const quickActions = $derived(
    (snapshot?.actions ?? []).filter((action) => QUICK_IDS.includes(action.id)),
  );
  const moreActions = $derived(
    (snapshot?.actions ?? []).filter((action) => !QUICK_IDS.includes(action.id)),
  );
  const selection = $derived(snapshot?.selection ?? '');
  const finalText = $derived(snapshot?.finalText ?? '');
  const diff = $derived(diffWords(selection, finalText));
  const originalParts = $derived(diff.filter((part) => part.kind !== 'add'));
  const resultParts = $derived(diff.filter((part) => part.kind !== 'del'));

  function shortkey(id: string): string {
    const accelerator = hotkeys[id];
    return accelerator ? formatAccelerator(accelerator, isMac) : '';
  }

  function actionHint(action: WritingAction): string {
    if (action.kind === 'summary') return `${action.name} — opens in a chat window`;
    return action.name;
  }

  async function run<T>(work: Promise<T>): Promise<T | null> {
    commandError = '';
    try {
      return await work;
    } catch (error) {
      commandError = String(error);
      return null;
    }
  }

  onMount(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    (async () => {
      try {
        const [panel, state] = await Promise.all([api.panelGetState(), api.getState()]);
        if (disposed) return;
        snapshot = panel;
        hotkeys = state.settings.hotkeys;
        isMac = state.platform === 'macos';
      } catch (error) {
        commandError = String(error);
      }
      const offPanel = await onPanelState((next) => {
        snapshot = next;
      });
      if (disposed) offPanel();
      else unlisteners.push(offPanel);
      const offState = await onStateUpdate((next) => {
        hotkeys = next.settings.hotkeys;
        isMac = next.platform === 'macos';
      });
      if (disposed) offState();
      else unlisteners.push(offState);
    })();

    const onKeydown = (event: KeyboardEvent) => {
      if (event.isComposing) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        void run(api.panelClose());
        return;
      }
      if (event.key !== 'Enter' || event.shiftKey) return;
      const target = event.target as HTMLElement | null;
      const tag = target?.tagName ?? '';
      if (tag === 'BUTTON' || tag === 'SELECT' || tag === 'TEXTAREA') return;
      if (snapshot?.phase === 'done' && refine.trim() === '') {
        event.preventDefault();
        void replace();
      }
    };
    window.addEventListener('keydown', onKeydown);
    const onFocus = () => {
      if (snapshot?.phase === 'choosing') promptInput?.focus();
      else if (snapshot?.phase === 'done') refineInput?.focus();
    };
    window.addEventListener('focus', onFocus);

    return () => {
      disposed = true;
      unlisteners.forEach((off) => off());
      window.removeEventListener('keydown', onKeydown);
      window.removeEventListener('focus', onFocus);
      clearTimeout(copyTimer);
    };
  });

  // Reset transient UI when the phase changes.
  $effect(() => {
    const phase = snapshot?.phase;
    if (phase === 'choosing') {
      prompt = '';
      refine = '';
      tab = 'result';
      copied = false;
      commandError = '';
      moreOpen = false;
      sending = false;
      tick().then(() => promptInput?.focus());
    } else if (phase === 'done') {
      refine = '';
      tab = 'result';
      copied = false;
      commandError = '';
      tick().then(() => refineInput?.focus());
    } else if (phase === 'idle') {
      prompt = '';
      refine = '';
      tab = 'result';
      moreOpen = false;
      commandError = '';
    }
  });

  // Keep the window exactly as tall as the card.
  $effect(() => {
    const el = panelEl;
    if (!el || !snapshot || snapshot.phase === 'idle') return;
    let frame = 0;
    const report = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const height = Math.ceil(el.getBoundingClientRect().height);
        if (height > 0) api.panelResize(Math.min(900, Math.max(120, height))).catch(() => {});
      });
    };
    const observer = new ResizeObserver(report);
    observer.observe(el);
    report();
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  });

  // Follow the stream.
  $effect(() => {
    if (snapshot?.phase === 'streaming' && resultEl) {
      void snapshot.resultText;
      resultEl.scrollTop = resultEl.scrollHeight;
    }
  });

  async function runAction(action: WritingAction) {
    if (sending) return;
    sending = true;
    try {
      const next = await run(api.panelAction(action.id));
      if (next) snapshot = next;
    } finally {
      sending = false;
    }
  }

  async function runPrompt() {
    const instruction = prompt.trim();
    if (!instruction || sending) return;
    sending = true;
    try {
      const next = await run(api.panelCustom(instruction));
      if (next) snapshot = next;
    } finally {
      sending = false;
    }
  }

  async function submitRefine() {
    const change = refine.trim();
    if (!change || snapshot?.phase !== 'done') return;
    refine = '';
    const next = await run(api.panelRefine(change));
    if (next) snapshot = next;
  }

  async function selectOption(index: number) {
    const next = await run(api.panelOption(index));
    if (next) snapshot = next;
    tick().then(() => refineInput?.focus());
  }

  async function stop() {
    const next = await run(api.panelStop());
    if (next) snapshot = next;
  }

  async function retry() {
    const next = await run(api.panelRetry());
    if (next) snapshot = next;
  }

  async function copyResult() {
    await run(api.panelCopy());
    copied = true;
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => (copied = false), 1500);
    tick().then(() => refineInput?.focus());
  }

  async function replace() {
    if (snapshot?.phase !== 'done' || !finalText) return;
    await run(api.panelReplace());
  }

  async function explain() {
    await run(api.panelExplain());
  }

  async function openSettings() {
    await run(api.panelOpenSettings());
  }

  function onPromptKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      event.stopPropagation();
      void runPrompt();
    }
  }

  function onRefineKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      event.stopPropagation();
      if (refine.trim()) void submitRefine();
      else void replace();
    }
  }
</script>

<div class="panel-window">
  {#if snapshot && snapshot.phase !== 'idle'}
    <section class="panel" bind:this={panelEl} data-phase={snapshot.phase} aria-label="Inkwell">
      <header class="p-head">
        <div class="p-brand">
          <Logo size={24} />
          <span class="p-title">Inkwell</span>
        </div>
        <div class="p-head-right">
          <span class="provider" title="Model in use">
            <span class="pdot"></span>
            <span class="provider-text">{snapshot.providerLabel}</span>
          </span>
          <button
            class="icon-btn"
            onclick={openSettings}
            title="Open Inkwell settings"
            aria-label="Open Inkwell settings"
          >
            <Icon name="settings" size={16} />
          </button>
        </div>
      </header>

      {#if snapshot.phase === 'choosing'}
        <div class="p-body">
          <div class="selection">
            <div class="selection-meta">
              <span class="app-pill">
                <Icon name="file-text" size={12} />
                {snapshot.appName || 'Selected text'}
              </span>
              <span class="muted small">{wordCount(selection)} words</span>
            </div>
            <p class="selection-text">“{snippet(selection, 150)}”</p>
          </div>

          <div class="prompt-row">
            <Icon name="sparkles" size={17} class="prompt-icon" />
            <input
              bind:this={promptInput}
              bind:value={prompt}
              class="prompt-input"
              type="text"
              placeholder="Ask Inkwell to transform your writing…"
              aria-label="Custom instruction"
              spellcheck="false"
              autocomplete="off"
              onkeydown={onPromptKeydown}
            />
            <kbd class="kbd prompt-hint">{enterHint(isMac)}</kbd>
          </div>

          {#if commandError}
            <div class="inline-error"><Icon name="alert" size={14} /> {commandError}</div>
          {/if}

          {#if quickActions.length > 0}
            <div class="action-grid">
              {#each quickActions as action (action.id)}
                <button
                  class="action-btn"
                  onclick={() => runAction(action)}
                  disabled={sending}
                  title={actionHint(action)}
                >
                  <span class="action-label">
                    <Icon name={actionIcon(action)} size={15} />
                    <span class="action-name">{action.name}</span>
                  </span>
                  {#if shortkey(action.id)}
                    <kbd class="kbd action-key">{shortkey(action.id)}</kbd>
                  {/if}
                </button>
              {/each}
              {#if moreActions.length > 0}
                <button
                  class="action-btn more-btn"
                  class:open={moreOpen}
                  onclick={() => (moreOpen = !moreOpen)}
                  aria-expanded={moreOpen}
                >
                  <span class="action-label">
                    <Icon name="dots" size={15} />
                    <span class="action-name">More Actions</span>
                  </span>
                  <Icon name={moreOpen ? 'chevron-up' : 'chevron-down'} size={15} />
                </button>
              {/if}
            </div>
          {/if}

          {#if moreOpen && moreActions.length > 0}
            <div class="action-grid more-grid">
              {#each moreActions as action (action.id)}
                <button
                  class="action-btn subtle"
                  onclick={() => runAction(action)}
                  disabled={sending}
                  title={actionHint(action)}
                >
                  <span class="action-label">
                    <Icon name={actionIcon(action)} size={15} />
                    <span class="action-name">{action.name}</span>
                  </span>
                  {#if shortkey(action.id)}
                    <kbd class="kbd action-key">{shortkey(action.id)}</kbd>
                  {/if}
                </button>
              {/each}
            </div>
          {/if}
        </div>

        <footer class="p-foot">
          <span class="hint-item"><kbd class="kbd">{escapeHint(isMac)}</kbd> Close</span>
          <span class="hint-item"><kbd class="kbd">{enterHint(isMac)}</kbd> Run prompt</span>
        </footer>
      {:else if snapshot.phase === 'streaming'}
        <div class="p-body">
          <div class="action-bar">
            <span class="action-chip">
              <Icon name={actionIcon(snapshot.activeAction ?? { id: 'custom', name: 'Custom', instruction: '', kind: 'inline', isBuiltIn: false })} size={14} />
              {snapshot.activeAction?.name ?? 'Custom'}
            </span>
            <span class="streaming-note"><span class="spinner"></span> Generating…</span>
          </div>
          <div class="result-box streaming" bind:this={resultEl}>
            {#if snapshot.resultText}
              <span class="result-text">{snapshot.resultText}</span><span class="caret">▍</span>
            {:else}
              <span class="thinking"><span class="caret">▍</span></span>
            {/if}
          </div>
        </div>
        <footer class="p-foot">
          <button class="btn secondary sm" onclick={stop}>
            <Icon name="stop" size={13} /> Stop
          </button>
          <span class="hint-item"><kbd class="kbd">{escapeHint(isMac)}</kbd> Close</span>
        </footer>
      {:else if snapshot.phase === 'done'}
        <div class="p-body">
          <div class="action-bar">
            <span class="action-chip">
              <Icon name={actionIcon(snapshot.activeAction ?? { id: 'custom', name: 'Custom', instruction: '', kind: 'inline', isBuiltIn: false })} size={14} />
              {snapshot.activeAction?.name ?? 'Custom'}
            </span>
            <div class="tabs" role="tablist" aria-label="Result view">
              <button
                role="tab"
                aria-selected={tab === 'result'}
                class:active={tab === 'result'}
                onclick={() => (tab = 'result')}
              >
                Result
              </button>
              <button
                role="tab"
                aria-selected={tab === 'changes'}
                class:active={tab === 'changes'}
                onclick={() => (tab = 'changes')}
              >
                Show changes
              </button>
            </div>
          </div>

          {#if tab === 'result'}
            {#if snapshot.options.length > 0}
              <div class="options" role="radiogroup" aria-label="Choose a version">
                {#each snapshot.options as option, index (index)}
                  <button
                    class="option"
                    class:selected={snapshot.selectedOption === index}
                    role="radio"
                    aria-checked={snapshot.selectedOption === index}
                    onclick={() => selectOption(index)}
                  >
                    <span class="option-letter">{String.fromCharCode(65 + index)}</span>
                    <span class="option-text">{option}</span>
                    <span class="option-check">
                      {#if snapshot.selectedOption === index}
                        <Icon name="check" size={15} />
                      {/if}
                    </span>
                  </button>
                {/each}
              </div>
            {:else}
              <div class="result-box">
                <p class="result-text">{snapshot.resultText}</p>
              </div>
            {/if}
          {:else}
            <div class="diff-view">
              <div class="diff-card original">
                <span class="diff-label">Original</span>
                <p class="diff-text">
                  {#each originalParts as part, index (index)}<span class:del={part.kind === 'del'}>{part.text}</span>{/each}
                </p>
              </div>
              <div class="diff-card improved">
                <span class="diff-label primary-label">Result</span>
                <p class="diff-text">
                  {#each resultParts as part, index (index)}<span class:add={part.kind === 'add'}>{part.text}</span>{/each}
                </p>
              </div>
            </div>
          {/if}

          <div class="refine-row">
            <Icon name="edit" size={15} class="prompt-icon" />
            <input
              bind:this={refineInput}
              bind:value={refine}
              class="prompt-input refine-input"
              type="text"
              placeholder="Ask for a change… e.g. Make it shorter"
              aria-label="Refine result"
              spellcheck="false"
              autocomplete="off"
              onkeydown={onRefineKeydown}
            />
            <kbd class="kbd prompt-hint">{enterHint(isMac)}</kbd>
          </div>
          {#if commandError}
            <div class="inline-error"><Icon name="alert" size={14} /> {commandError}</div>
          {/if}
        </div>

        <footer class="p-foot footer-actions">
          <div class="foot-left">
            <button class="btn secondary sm" onclick={copyResult} disabled={!finalText}>
              <Icon name={copied ? 'check' : 'copy'} size={14} />
              {copied ? 'Copied' : 'Copy'}
            </button>
            <button class="btn secondary sm" onclick={explain} disabled={!finalText}>
              <Icon name="message-square" size={14} /> Explain
            </button>
          </div>
          <button class="btn primary replace-btn" onclick={replace} disabled={!finalText}>
            <Icon name="check" size={15} />
            Replace Selection
            <kbd class="kbd on-primary">{enterHint(isMac)}</kbd>
          </button>
        </footer>
      {:else if snapshot.phase === 'failed'}
        <div class="p-body">
          {#if snapshot.activeAction}
            <div class="action-bar">
              <span class="action-chip">
                <Icon name={actionIcon(snapshot.activeAction)} size={14} />
                {snapshot.activeAction.name}
              </span>
            </div>
          {/if}
          <div class="error-box" role="alert">
            <Icon name="alert" size={17} />
            <div class="grow">
              <p class="error-message">{snapshot.error}</p>
              {#if snapshot.needsSettings}
                <button class="link-btn error-link" onclick={openSettings}>
                  Open Settings <Icon name="arrow-right" size={13} />
                </button>
              {/if}
            </div>
          </div>
          {#if commandError}
            <div class="inline-error"><Icon name="alert" size={14} /> {commandError}</div>
          {/if}
        </div>
        <footer class="p-foot">
          <button class="btn ghost sm" onclick={() => run(api.panelClose())}>Close</button>
          <div class="foot-left">
            {#if snapshot.needsSettings}
              <button class="btn secondary sm" onclick={openSettings}>Open Settings</button>
            {/if}
            <button class="btn primary sm" onclick={retry}>
              <Icon name="refresh" size={13} /> Retry
            </button>
          </div>
        </footer>
      {/if}
    </section>
  {/if}
</div>

<style>
  .panel-window {
    width: 100vw;
    height: 100vh;
    overflow: hidden;
    background: transparent;
    display: block;
  }

  .panel {
    width: 100%;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    overflow: hidden;
    animation: panel-in 140ms ease-out;
  }

  @keyframes panel-in {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.992);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .p-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 12px 10px 14px;
    border-bottom: 1px solid var(--border);
    flex-shrink: 0;
  }

  .p-brand {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .p-title {
    font-family: var(--font-display);
    font-size: 14.5px;
    font-weight: 650;
    letter-spacing: -0.005em;
  }

  .p-head-right {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .provider {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--bg-low);
    font-size: 11.5px;
    font-weight: 550;
    color: var(--text-variant);
    min-width: 0;
    max-width: 250px;
  }

  .provider-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pdot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--primary);
    flex-shrink: 0;
  }

  .p-body {
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .selection {
    background: var(--surface-high);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 9px 11px;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .selection-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .app-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    font-weight: 600;
    color: var(--primary);
    background: var(--primary-soft);
    padding: 2px 8px;
    border-radius: 999px;
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .small {
    font-size: 11px;
  }

  .selection-text {
    font-size: 12.5px;
    line-height: 1.5;
    color: var(--text-variant);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .prompt-row,
  .refine-row {
    position: relative;
    display: flex;
    align-items: center;
    background: var(--bg-low);
    border: 1px solid var(--border);
    border-radius: 10px;
    transition: border-color var(--speed) ease, box-shadow var(--speed) ease;
  }

  .prompt-row:focus-within,
  .refine-row:focus-within {
    border-color: var(--primary);
    box-shadow: 0 0 0 3px var(--primary-soft);
  }

  .prompt-icon {
    position: absolute;
    left: 11px;
    color: var(--primary);
    pointer-events: none;
  }

  .prompt-input {
    flex: 1 1 auto;
    min-width: 0;
    height: 38px;
    background: transparent;
    border: none;
    outline: none;
    padding: 0 44px 0 36px;
    font-size: 13px;
    color: var(--text);
  }

  .prompt-input::placeholder {
    color: var(--text-faint);
  }

  .prompt-hint {
    position: absolute;
    right: 8px;
    height: 20px;
    padding: 3px 6px;
    font-size: 10.5px;
    pointer-events: none;
  }

  .inline-error {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--error);
    background: var(--error-soft);
    border-radius: 8px;
    padding: 6px 9px;
  }

  .action-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 7px;
  }

  .more-grid {
    padding-top: 9px;
    border-top: 1px solid var(--border);
    animation: reveal 140ms ease-out;
  }

  @keyframes reveal {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }

  .action-btn {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 36px;
    padding: 7px 9px 7px 10px;
    border-radius: 9px;
    border: 1px solid var(--border);
    background: var(--surface-high);
    color: var(--text);
    font-size: 12.5px;
    font-weight: 550;
    text-align: left;
    transition: background var(--speed) ease, border-color var(--speed) ease, color var(--speed) ease;
    min-width: 0;
  }

  .action-btn:hover:not(:disabled) {
    background: var(--surface-highest);
    border-color: var(--primary);
  }

  .action-btn:disabled {
    opacity: 0.55;
  }

  .action-btn.subtle {
    background: var(--surface);
  }

  .action-btn.subtle:hover:not(:disabled) {
    background: var(--surface-high);
  }

  .action-label {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1 1 auto;
    color: var(--text);
  }

  .action-label :global(svg) {
    color: var(--primary);
    flex-shrink: 0;
  }

  .action-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .action-key {
    flex-shrink: 0;
    font-size: 10px;
    padding: 3px 5px;
    background: var(--bg-low);
  }

  .more-btn {
    background: transparent;
    border-style: dashed;
    color: var(--text-variant);
  }

  .more-btn .action-label {
    color: var(--text-variant);
  }

  .more-btn .action-label :global(svg) {
    color: var(--text-variant);
  }

  .more-btn.open .action-label :global(svg),
  .more-btn.open .action-label {
    color: var(--primary);
  }

  .p-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 14px;
    background: var(--bg-low);
    border-top: 1px solid var(--border);
    flex-shrink: 0;
  }

  .footer-actions {
    padding: 10px 12px;
  }

  .hint-item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-faint);
  }

  .hint-item .kbd {
    font-size: 10px;
    padding: 3px 5px;
    background: var(--surface-high);
  }

  .action-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 28px;
  }

  .action-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border-radius: 999px;
    background: var(--primary-soft);
    color: var(--primary);
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }

  .streaming-note {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--text-variant);
    white-space: nowrap;
  }

  .result-box {
    background: var(--surface-high);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px 13px;
    max-height: 320px;
    overflow-y: auto;
    font-size: 13.5px;
    line-height: 1.62;
  }

  .result-box.streaming {
    min-height: 84px;
    max-height: 360px;
  }

  .result-text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    margin: 0;
    color: var(--text);
  }

  .caret {
    color: var(--primary);
    animation: blink 1s steps(1) infinite;
    font-size: 12px;
  }

  .tabs {
    display: inline-flex;
    padding: 2px;
    gap: 2px;
    background: var(--bg-low);
    border: 1px solid var(--border);
    border-radius: 8px;
    flex-shrink: 0;
  }

  .tabs button {
    height: 24px;
    padding: 0 10px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-variant);
    transition: background var(--speed) ease, color var(--speed) ease;
  }

  .tabs button:hover {
    color: var(--text);
  }

  .tabs button.active {
    background: var(--surface-high);
    color: var(--text);
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 7px;
    max-height: 360px;
    overflow-y: auto;
  }

  .option {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    text-align: left;
    padding: 10px 11px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: var(--surface-high);
    transition: border-color var(--speed) ease, background var(--speed) ease;
  }

  .option:hover {
    border-color: var(--border-strong);
  }

  .option.selected {
    border-color: var(--primary);
    background: var(--primary-soft);
  }

  .option-letter {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: 6px;
    background: var(--bg-low);
    border: 1px solid var(--border);
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    color: var(--text-variant);
    flex-shrink: 0;
    margin-top: 1px;
  }

  .option.selected .option-letter {
    background: var(--primary);
    border-color: var(--primary);
    color: var(--on-primary);
  }

  .option-text {
    flex: 1 1 auto;
    font-size: 13px;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text);
  }

  .option-check {
    width: 18px;
    color: var(--primary);
    flex-shrink: 0;
    margin-top: 2px;
  }

  .diff-view {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 340px;
    overflow-y: auto;
  }

  .diff-card {
    border-radius: 10px;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    border: 1px solid var(--border);
    background: var(--bg-low);
  }

  .diff-card.improved {
    background: var(--surface-high);
    border-color: var(--primary-soft-strong);
  }

  .diff-label {
    font-size: 10.5px;
    font-weight: 650;
    text-transform: uppercase;
    letter-spacing: 0.07em;
    color: var(--text-faint);
  }

  .primary-label {
    color: var(--primary);
  }

  .diff-text {
    font-size: 12.5px;
    line-height: 1.65;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text-variant);
    margin: 0;
  }

  .diff-card.improved .diff-text {
    color: var(--text);
  }

  .diff-text .del {
    background: var(--diff-del-bg);
    color: var(--diff-del-text);
    text-decoration: line-through;
    border-radius: 3px;
    padding: 1px 3px;
  }

  .diff-text .add {
    background: var(--diff-add-bg);
    color: var(--diff-add-text);
    border-radius: 3px;
    padding: 1px 3px;
  }

  .foot-left {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .replace-btn {
    padding: 0 12px;
    height: 34px;
    gap: 6px;
  }

  .replace-btn .kbd.on-primary {
    background: rgba(0, 0, 0, 0.18);
    border-color: transparent;
    color: inherit;
    padding: 3px 5px;
    font-size: 10.5px;
    opacity: 0.85;
  }

  .error-box {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 12px 13px;
    border-radius: 10px;
    background: var(--error-soft);
    border: 1px solid transparent;
    color: var(--error);
    font-size: 13px;
    line-height: 1.5;
  }

  .error-box :global(svg) {
    flex-shrink: 0;
    margin-top: 1px;
  }

  .error-message {
    color: var(--text);
    margin: 0;
  }

  .error-link {
    margin-top: 6px;
    font-size: 12.5px;
  }

  @keyframes blink {
    0%,
    45% {
      opacity: 1;
    }
    50%,
    95% {
      opacity: 0;
    }
    100% {
      opacity: 1;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .caret {
      animation: none;
    }
  }
</style>
