<script lang="ts">
  import { onDestroy } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import Modal from '../components/Modal.svelte';
  import Toggle from '../components/Toggle.svelte';
  import { api } from '../lib/api';
  import { fullDate, snippet, timeAgo } from '../lib/format';
  import { app } from '../lib/store.svelte';
  import type { AppSnapshot, HistoryEntry } from '../lib/types';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  let confirmClear = $state(false);
  let clearing = $state(false);
  let copiedId = $state('');
  let copyTimer: ReturnType<typeof setTimeout> | undefined;

  const isMac = $derived(snapshot.platform === 'macos');
  const entries = $derived(snapshot.history);

  onDestroy(() => clearTimeout(copyTimer));

  async function setEnabled(enabled: boolean) {
    await app.save((draft) => {
      draft.historyEnabled = enabled;
    });
  }

  async function clearHistory() {
    if (clearing) return;
    clearing = true;
    try {
      const next = await api.clearHistory();
      app.apply(next);
      confirmClear = false;
      app.toast('History cleared.');
    } catch (error) {
      app.toast(String(error));
    } finally {
      clearing = false;
    }
  }

  async function copy(entry: HistoryEntry) {
    try {
      await api.copyText(entry.result);
      copiedId = entry.id;
      clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        if (copiedId === entry.id) copiedId = '';
      }, 1500);
    } catch (error) {
      app.toast(String(error));
    }
  }
</script>

<div class="page">
  <div class="page-inner">
    <div class="page-head">
      <div>
        <h1 class="page-title">History</h1>
        <p class="page-sub">
          Your recent results, kept only on this {isMac ? 'Mac' : 'PC'}. They are never uploaded
          or synced.
        </p>
      </div>
      {#if entries.length > 0}
        <button class="btn danger" onclick={() => (confirmClear = true)}>
          <Icon name="trash" size={15} /> Clear History
        </button>
      {/if}
    </div>

    <div class="card-list">
      <div class="setting-row">
        <div class="setting-info">
          <span class="setting-title">Save recent results on this {isMac ? 'Mac' : 'PC'}</span>
          <span class="setting-desc">
            When on, Inkwell keeps up to 50 of your latest results so you can copy them again
            later. Turn it off to stop saving new results.
          </span>
        </div>
        <div class="setting-control">
          <Toggle
            checked={snapshot.settings.historyEnabled}
            label="Save recent results"
            onchange={setEnabled}
          />
        </div>
      </div>
    </div>

    {#if entries.length === 0}
      <div class="card empty-history">
        <div class="empty-ico"><Icon name="history" size={22} /></div>
        <div>
          <p class="empty-title">Nothing saved yet.</p>
          <p class="setting-desc">
            {#if snapshot.settings.historyEnabled}
              Run an action from the panel and its result will appear here.
            {:else}
              Turn on saving above and your next results will show up here.
            {/if}
          </p>
        </div>
      </div>
    {:else}
      <div class="group">
        <h2 class="section-label">
          Recent · {entries.length} {entries.length === 1 ? 'result' : 'results'}
        </h2>
        <div class="history-list">
          {#each entries as entry (entry.id || `${entry.date}-${entry.action}`)}
            <article class="entry">
              <div class="entry-head">
                <div class="entry-meta">
                  <span class="entry-action">{entry.action}</span>
                  <span class="entry-sep">·</span>
                  <span class="entry-date" title={fullDate(entry.date)}>
                    {fullDate(entry.date)} <span class="ago">({timeAgo(entry.date)})</span>
                  </span>
                </div>
                <button
                  class="btn secondary sm"
                  onclick={() => copy(entry)}
                  title="Copy result"
                >
                  <Icon name={copiedId === entry.id ? 'check' : 'copy'} size={13} />
                  {copiedId === entry.id ? 'Copied' : 'Copy'}
                </button>
              </div>
              <p class="entry-result">{snippet(entry.result, 420)}</p>
              {#if entry.original}
                <p class="entry-original">
                  <span class="original-label">Original</span>
                  {snippet(entry.original, 200)}
                </p>
              {/if}
            </article>
          {/each}
        </div>
      </div>
    {/if}
  </div>
</div>

{#if confirmClear}
  <Modal title="Clear all history?" onclose={() => (confirmClear = false)}>
    <p class="hint">
      This permanently removes all {entries.length} saved {entries.length === 1
        ? 'result'
        : 'results'}
      from this {isMac ? 'Mac' : 'PC'}. It can't be undone.
    </p>
    {#snippet actions()}
      <button class="btn secondary" onclick={() => (confirmClear = false)}>Cancel</button>
      <button class="btn danger solid" onclick={clearHistory} disabled={clearing}>
        {#if clearing}<span class="spinner"></span>{/if}
        <Icon name="trash" size={14} /> Clear History
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .empty-history {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 26px 22px;
  }

  .empty-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 46px;
    height: 46px;
    border-radius: 12px;
    background: var(--surface-high);
    color: var(--text-variant);
    flex-shrink: 0;
  }

  .empty-title {
    font-family: var(--font-display);
    font-size: 14.5px;
    font-weight: 650;
    margin-bottom: 3px;
  }

  .history-list {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .entry {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 16px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--border);
    background: var(--surface);
    transition: border-color var(--speed) ease;
  }

  .entry:hover {
    border-color: var(--border-strong);
  }

  .entry-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .entry-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    flex-wrap: wrap;
  }

  .entry-action {
    font-size: 12px;
    font-weight: 650;
    color: var(--primary);
    background: var(--primary-soft);
    border-radius: 999px;
    padding: 2px 9px;
    white-space: nowrap;
  }

  .entry-sep {
    color: var(--text-faint);
  }

  .entry-date {
    font-size: 12px;
    color: var(--text-variant);
    white-space: nowrap;
  }

  .ago {
    color: var(--text-faint);
  }

  .entry-result {
    font-size: 13.5px;
    line-height: 1.55;
    color: var(--text);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .entry-original {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-faint);
    border-left: 2px solid var(--border);
    padding-left: 9px;
    display: -webkit-box;
    -webkit-line-clamp: 1;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .original-label {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--text-faint);
    margin-right: 5px;
  }
</style>
