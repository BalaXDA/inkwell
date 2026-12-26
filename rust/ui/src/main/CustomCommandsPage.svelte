<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import Modal from '../components/Modal.svelte';
  import ShortcutRecorder from '../components/ShortcutRecorder.svelte';
  import { app } from '../lib/store.svelte';
  import { formatAccelerator } from '../lib/keys';
  import { snippet } from '../lib/format';
  import type { ActionKind, AppSnapshot, WritingAction } from '../lib/types';

  interface Props {
    snapshot: AppSnapshot;
  }
  let { snapshot }: Props = $props();

  interface Draft {
    id: string;
    name: string;
    instruction: string;
    kind: ActionKind;
    shortcut: string;
  }

  function newId(): string {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
      return crypto.randomUUID();
    }
    return `${Date.now().toString(16)}-${Math.random().toString(16).slice(2, 10)}`;
  }

  function blankDraft(): Draft {
    return { id: newId(), name: '', instruction: '', kind: 'inline', shortcut: '' };
  }

  let selectedId = $state<string | null>(null);
  let draft = $state<Draft>(blankDraft());
  let shortcutError = $state('');
  let saving = $state(false);
  let confirmDelete = $state(false);

  const isMac = $derived(snapshot.platform === 'macos');
  const commands = $derived(snapshot.settings.customCommands);
  const isNew = $derived(selectedId === null);
  const canSave = $derived(
    draft.name.trim().length > 0 && draft.instruction.trim().length > 0 && !saving,
  );

  function select(id: string) {
    const command = snapshot.settings.customCommands.find((item) => item.id === id);
    if (!command) {
      startNew();
      return;
    }
    selectedId = id;
    draft = {
      id: command.id,
      name: command.name,
      instruction: command.instruction,
      kind: command.kind,
      shortcut: snapshot.settings.hotkeys[command.id] ?? '',
    };
    shortcutError = '';
  }

  function startNew() {
    selectedId = null;
    draft = blankDraft();
    shortcutError = '';
  }

  function cancel() {
    if (selectedId) select(selectedId);
    else startNew();
  }

  onMount(() => {
    const first = snapshot.settings.customCommands[0];
    if (first) select(first.id);
  });

  async function save() {
    const name = draft.name.trim();
    const instruction = draft.instruction.trim();
    if (!name || !instruction || saving) return;
    saving = true;
    const id = draft.id || newId();
    const outcome = await app.save((settings) => {
      const command: WritingAction = {
        id,
        name,
        instruction,
        kind: draft.kind,
        isBuiltIn: false,
      };
      const index = settings.customCommands.findIndex((item) => item.id === id);
      if (index >= 0) settings.customCommands[index] = command;
      else settings.customCommands.push(command);
      if (draft.shortcut) settings.hotkeys[id] = draft.shortcut;
      else delete settings.hotkeys[id];
    });
    saving = false;
    if (!outcome) return;
    const saved = outcome.state.settings.customCommands.find((item) => item.id === id);
    selectedId = id;
    if (saved) {
      draft = {
        id: saved.id,
        name: saved.name,
        instruction: saved.instruction,
        kind: saved.kind,
        shortcut: outcome.state.settings.hotkeys[saved.id] ?? '',
      };
    }
    if (outcome.shortcutError) {
      shortcutError = outcome.shortcutError;
      app.toast('Command saved. Shortcut not changed.');
    } else {
      shortcutError = '';
      app.toast('Command saved.');
    }
  }

  async function removeSelected() {
    if (!selectedId) return;
    const id = selectedId;
    confirmDelete = false;
    await app.save((settings) => {
      settings.customCommands = settings.customCommands.filter((item) => item.id !== id);
      delete settings.hotkeys[id];
    });
    const remaining = app.snapshot?.settings.customCommands ?? [];
    if (remaining.length > 0) select(remaining[0].id);
    else startNew();
    app.toast('Command deleted.');
  }

  function savedShortcut(id: string): string {
    return formatAccelerator(snapshot.settings.hotkeys[id], isMac);
  }
</script>

<div class="page">
  <div class="page-inner">
    <div class="page-head">
      <div>
        <h1 class="page-title">Custom Commands</h1>
        <p class="page-sub">
          Save instructions you use often. They appear in the panel with the other actions, and can
          have their own shortcut.
        </p>
      </div>
      <button class="btn primary" onclick={startNew}>
        <Icon name="plus" size={15} /> New Command
      </button>
    </div>

    <div class="custom-layout">
      <div class="cmd-column">
        {#if commands.length === 0}
          <div class="card empty-note">
            No custom commands yet. Create one to reuse your favorite instruction in a single click.
          </div>
        {:else}
          <div class="cmd-list">
            {#each commands as command (command.id)}
              <button
                class="cmd-card"
                class:active={selectedId === command.id}
                onclick={() => select(command.id)}
              >
                <span class="cmd-icon">
                  <Icon name={command.kind === 'summary' ? 'message-square' : 'edit'} size={15} />
                </span>
                <span class="cmd-body">
                  <span class="cmd-top">
                    <span class="cmd-name">{command.name}</span>
                    {#if savedShortcut(command.id)}
                      <kbd class="kbd">{savedShortcut(command.id)}</kbd>
                    {/if}
                  </span>
                  <span class="cmd-desc">{snippet(command.instruction, 74)}</span>
                </span>
              </button>
            {/each}
          </div>
        {/if}
        <div class="banner info tip">
          <Icon name="info" size={15} />
          <span>
            Custom commands can replace your selection or open in a chat window for follow-up
            questions.
          </span>
        </div>
      </div>

      <div class="card editor">
        <div class="editor-head">
          <h2>{isNew ? 'New command' : 'Edit command'}</h2>
          {#if !isNew}
            <button
              class="icon-btn danger-icon"
              title="Delete command"
              aria-label="Delete command"
              onclick={() => (confirmDelete = true)}
            >
              <Icon name="trash" size={16} />
            </button>
          {/if}
        </div>

        <div class="editor-body">
          <div class="field">
            <label class="field-label" for="command-name">Name</label>
            <input
              id="command-name"
              class="input"
              type="text"
              maxlength="60"
              placeholder="e.g. Shorten for Slack"
              bind:value={draft.name}
              spellcheck="false"
              autocomplete="off"
            />
          </div>

          <div class="field">
            <label class="field-label" for="command-instruction">Instructions</label>
            <textarea
              id="command-instruction"
              class="textarea"
              rows="5"
              placeholder="Tell Inkwell exactly how to rewrite the selected text…"
              bind:value={draft.instruction}
            ></textarea>
            <span class="hint">
              Written as a command to the model, for example “Turn this into three crisp bullet
              points, keeping every date and name.”
            </span>
          </div>

          <div class="field">
            <span class="field-label">Result</span>
            <div class="segmented" role="group" aria-label="Result type">
              <button
                type="button"
                aria-pressed={draft.kind === 'inline'}
                onclick={() => (draft.kind = 'inline')}
              >
                <Icon name="edit" size={13} /> Replaces selection
              </button>
              <button
                type="button"
                aria-pressed={draft.kind === 'summary'}
                onclick={() => (draft.kind = 'summary')}
              >
                <Icon name="message-square" size={13} /> Opens in window
              </button>
            </div>
            <span class="hint">
              {draft.kind === 'inline'
                ? 'The result replaces your selected text in the app you are using.'
                : 'The result opens in a chat window so you can ask follow-up questions.'}
            </span>
          </div>

          <div class="field">
            <span class="field-label">
              Shortcut <span class="optional">Optional</span>
            </span>
            <div class="row">
              <div class="grow">
                <ShortcutRecorder
                  wide
                  value={draft.shortcut}
                  mac={isMac}
                  placeholder="Add a shortcut"
                  onchange={(accelerator) => {
                    draft.shortcut = accelerator;
                    shortcutError = '';
                  }}
                />
              </div>
              {#if draft.shortcut}
                <button
                  class="icon-btn"
                  title="Remove shortcut"
                  aria-label="Remove shortcut"
                  onclick={() => {
                    draft.shortcut = '';
                    shortcutError = '';
                  }}
                >
                  <Icon name="x" size={15} />
                </button>
              {/if}
            </div>
            {#if shortcutError}
              <p class="error-text">{shortcutError}</p>
            {:else}
              <span class="hint">
                Press it with text selected to run this command right away. Shortcuts are saved
                with the command.
              </span>
            {/if}
          </div>
        </div>

        <div class="editor-foot">
          <button class="btn ghost" onclick={cancel}>Cancel</button>
          <button class="btn primary" onclick={save} disabled={!canSave}>
            {#if saving}<span class="spinner"></span>{/if}
            Save Command
          </button>
        </div>
      </div>
    </div>
  </div>
</div>

{#if confirmDelete}
  <Modal title="Delete this command?" onclose={() => (confirmDelete = false)}>
    <p class="hint">
      “{commands.find((item) => item.id === selectedId)?.name ?? 'This command'}” will be removed
      from your panel, along with its shortcut. This can't be undone.
    </p>
    {#snippet actions()}
      <button class="btn secondary" onclick={() => (confirmDelete = false)}>Cancel</button>
      <button class="btn danger solid" onclick={removeSelected}>
        <Icon name="trash" size={14} /> Delete
      </button>
    {/snippet}
  </Modal>
{/if}

<style>
  .custom-layout {
    display: grid;
    grid-template-columns: 290px minmax(0, 1fr);
    gap: 18px;
    align-items: start;
  }

  .cmd-column {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .cmd-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .cmd-card {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    text-align: left;
    padding: 11px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border);
    background: var(--surface);
    transition: border-color var(--speed) ease, background var(--speed) ease;
    min-width: 0;
  }

  .cmd-card:hover {
    border-color: var(--border-strong);
    background: var(--surface-high);
  }

  .cmd-card.active {
    border-color: var(--primary);
    background: var(--primary-soft);
  }

  .cmd-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: 8px;
    background: var(--surface-high);
    color: var(--primary);
    flex-shrink: 0;
  }

  .cmd-card.active .cmd-icon {
    background: var(--primary-soft-strong);
  }

  .cmd-body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1 1 auto;
  }

  .cmd-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .cmd-name {
    font-size: 13px;
    font-weight: 600;
    color: var(--text);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .cmd-desc {
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--text-variant);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .tip {
    align-items: flex-start;
  }

  .editor {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .editor-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 15px 18px 0;
  }

  .editor-head h2 {
    font-family: var(--font-display);
    font-size: 15.5px;
    font-weight: 650;
  }

  .danger-icon:hover {
    color: var(--error);
    background: var(--error-soft);
  }

  .editor-body {
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .optional {
    font-weight: 500;
    color: var(--text-faint);
    font-size: 11.5px;
    margin-left: 4px;
  }

  .editor-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 18px;
    border-top: 1px solid var(--border);
    background: var(--bg-low);
    border-radius: 0 0 var(--radius-lg) var(--radius-lg);
  }

  @media (max-width: 980px) {
    .custom-layout {
      grid-template-columns: 1fr;
    }
  }
</style>
