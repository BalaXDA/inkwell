<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import ShortcutRecorder from '../components/ShortcutRecorder.svelte';
  import { actionIcon } from '../lib/actionIcons';
  import { app } from '../lib/store.svelte';
  import type { AppSnapshot, WritingAction } from '../lib/types';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  let shortcutError = $state('');
  const isMac = $derived(snapshot.platform === 'macos');

  const inlineActions = $derived(
    snapshot.actions.filter((action) => action.isBuiltIn && action.kind === 'inline'),
  );
  const summaryActions = $derived(
    snapshot.actions.filter((action) => action.isBuiltIn && action.kind === 'summary'),
  );
  const customActions = $derived(snapshot.actions.filter((action) => !action.isBuiltIn));

  async function setShortcut(id: string, accelerator: string) {
    const outcome = await app.save((draft) => {
      if (accelerator) draft.hotkeys[id] = accelerator;
      else delete draft.hotkeys[id];
    });
    if (outcome) shortcutError = outcome.shortcutError || '';
  }

  async function setLanguage(language: string) {
    await app.save((draft) => {
      draft.translationLanguage = language;
    });
  }

  function isRefused(id: string): boolean {
    return snapshot.refusedShortcuts.includes(id);
  }
</script>

<div class="page">
  <div class="page-inner">
    <div class="page-head">
      <div>
        <h1 class="page-title">Actions</h1>
        <p class="page-sub">
          Everything you can run from the floating panel. Give an action its own shortcut to run it
          directly on selected text.
        </p>
      </div>
      <button class="btn secondary" onclick={() => app.navigate('custom')}>
        <Icon name="plus" size={15} /> New command
      </button>
    </div>

    <div class="banner info">
      <Icon name="info" size={15} />
      <span>
        Shortcuts need {isMac ? '⌘, ⌥ or ⌃' : 'Ctrl, Alt or Win'}. Press one while text is selected
        to run the action immediately; leave an action without a shortcut to reach it from the
        panel.
      </span>
    </div>

    {#if shortcutError}
      <div class="banner error" role="alert">
        <Icon name="alert" size={15} />
        <span>{shortcutError}</span>
      </div>
    {/if}

    <section class="group">
      <div class="group-head">
        <h2 class="section-label">Inline actions</h2>
        <span class="group-note">Replace the selected text</span>
      </div>
      <div class="card-list">
        {#each inlineActions as action (action.id)}
          {@render actionRow(action)}
        {/each}
      </div>
    </section>

    <section class="group">
      <div class="group-head">
        <h2 class="section-label">Summary actions</h2>
        <span class="group-note">Open in a chat window, with follow-ups</span>
      </div>
      <div class="card-list">
        {#each summaryActions as action (action.id)}
          {@render actionRow(action)}
        {/each}
      </div>
    </section>

    <section class="group">
      <div class="group-head">
        <h2 class="section-label">Custom commands</h2>
        <span class="group-note">{customActions.length} defined</span>
      </div>
      {#if customActions.length === 0}
        <div class="card pad empty-custom">
          <div class="grow">
            <p class="setting-title">No custom commands yet</p>
            <p class="setting-desc">
              Save an instruction you use often and it will appear in the panel with your other
              actions.
            </p>
          </div>
          <button class="btn secondary sm" onclick={() => app.navigate('custom')}>
            <Icon name="plus" size={14} /> Create one
          </button>
        </div>
      {:else}
        <div class="card-list">
          {#each customActions as action (action.id)}
            {@render actionRow(action)}
          {/each}
        </div>
        <div class="row">
          <button class="link-btn" onclick={() => app.navigate('custom')}>
            Manage custom commands <Icon name="arrow-right" size={13} />
          </button>
        </div>
      {/if}
    </section>
  </div>
</div>

{#snippet actionRow(action: WritingAction)}
  <div class="action-row">
    <span class="action-ico"><Icon name={actionIcon(action)} size={16} /></span>
    <div class="action-info">
      <div class="action-title-line">
        <span class="action-title">{action.name}</span>
        {#if action.kind === 'summary'}
          <span class="kind-tag">Chat</span>
        {/if}
        {#if isRefused(action.id)}
          <span class="badge warning">Unavailable on this system</span>
        {/if}
      </div>
      <p class="action-desc">{action.instruction}</p>
    </div>
    <div class="action-controls">
      {#if action.id === 'builtin.translate'}
        <select
          class="select sm"
          aria-label="Translate to"
          value={snapshot.settings.translationLanguage}
          onchange={(event) => setLanguage(event.currentTarget.value)}
        >
          {#each snapshot.translationLanguages as language (language)}
            <option value={language}>Translate to {language}</option>
          {/each}
        </select>
      {/if}
      <ShortcutRecorder
        value={snapshot.settings.hotkeys[action.id]}
        mac={isMac}
        placeholder="Add shortcut"
        onchange={(accelerator) => setShortcut(action.id, accelerator)}
      />
      {#if snapshot.settings.hotkeys[action.id]}
        <button
          class="icon-btn"
          title="Remove shortcut"
          aria-label={`Remove shortcut for ${action.name}`}
          onclick={() => setShortcut(action.id, '')}
        >
          <Icon name="x" size={15} />
        </button>
      {/if}
    </div>
  </div>
{/snippet}

<style>
  .group-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding: 0 2px;
  }

  .group-note {
    font-size: 12px;
    color: var(--text-faint);
  }

  .action-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 13px 16px;
    border-bottom: 1px solid var(--border);
  }

  .action-row:last-child {
    border-bottom: none;
  }

  .action-ico {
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

  .action-info {
    flex: 1 1 auto;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .action-title-line {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .action-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--text);
  }

  .kind-tag {
    font-size: 10px;
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--text-variant);
    background: var(--surface-high);
    border-radius: 999px;
    padding: 2px 6px;
  }

  .action-desc {
    font-size: 12px;
    line-height: 1.45;
    color: var(--text-variant);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .action-controls {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .empty-custom {
    display: flex;
    align-items: center;
    gap: 14px;
  }
</style>
