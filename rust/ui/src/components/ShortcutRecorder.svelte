<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api } from '../lib/api';
  import { eventToAccelerator, formatAccelerator } from '../lib/keys';

  interface Props {
    value?: string;
    mac: boolean;
    onchange: (accelerator: string) => void | Promise<void>;
    placeholder?: string;
    disabled?: boolean;
    wide?: boolean;
  }

  let {
    value = '',
    mac,
    onchange,
    placeholder = 'Set shortcut',
    disabled = false,
    wide = false,
  }: Props = $props();

  let recording = $state(false);
  let keyHandler: ((event: KeyboardEvent) => void) | null = null;
  let blurHandler: (() => void) | null = null;
  let disposed = false;

  function detach() {
    if (keyHandler) window.removeEventListener('keydown', keyHandler, true);
    if (blurHandler) window.removeEventListener('blur', blurHandler);
    keyHandler = null;
    blurHandler = null;
  }

  async function stop(apply: boolean, accelerator = '') {
    if (!recording) return;
    recording = false;
    detach();
    try {
      await api.shortcutRecording(false);
    } catch {
      // Ignore; the next settings save re-registers everything anyway.
    }
    if (apply && accelerator && !disposed) {
      await onchange(accelerator);
    }
  }

  async function start() {
    if (recording || disabled) return;
    recording = true;
    try {
      await api.shortcutRecording(true);
    } catch {
      // Recording still works locally if the backend call fails.
    }
    keyHandler = (event: KeyboardEvent) => {
      // Swallow every key while recording so the page doesn't react.
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat) return;
      if (event.key === 'Escape' && !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey) {
        stop(false);
        return;
      }
      const accelerator = eventToAccelerator(event);
      if (!accelerator) return; // bare modifier
      stop(true, accelerator);
    };
    blurHandler = () => {
      stop(false);
    };
    window.addEventListener('keydown', keyHandler, true);
    window.addEventListener('blur', blurHandler);
  }

  onDestroy(() => {
    disposed = true;
    if (recording) {
      recording = false;
      detach();
      api.shortcutRecording(false).catch(() => {});
    }
  });
</script>

<button
  type="button"
  class="recorder"
  class:recording
  class:wide
  class:empty={!value && !recording}
  disabled={disabled}
  onclick={start}
  title={recording ? 'Press the keys you want, or Esc to cancel' : 'Click, then press the shortcut'}
>
  {#if recording}
    <span class="rec-dot"></span>
    <span>Press keys…</span>
  {:else if value}
    <kbd class="kbd">{formatAccelerator(value, mac)}</kbd>
  {:else}
    <span>{placeholder}</span>
  {/if}
</button>

<style>
  .recorder {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    min-width: 104px;
    height: 32px;
    padding: 0 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-high);
    color: var(--text);
    font-size: 12.5px;
    font-weight: 550;
    transition: border-color var(--speed) ease, background var(--speed) ease,
      box-shadow var(--speed) ease;
    white-space: nowrap;
  }
  .recorder:hover:not(:disabled) {
    border-color: var(--border-strong);
    background: var(--surface-highest);
  }
  .recorder.empty {
    color: var(--text-variant);
    border-style: dashed;
    background: transparent;
  }
  .recorder.recording {
    border-color: var(--primary);
    background: var(--primary-soft);
    color: var(--primary);
    box-shadow: 0 0 0 3px var(--primary-soft);
  }
  .recorder.wide {
    width: 100%;
    justify-content: space-between;
    height: 36px;
    padding: 0 12px;
  }
  .recorder:disabled {
    opacity: 0.5;
  }
  .rec-dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    background: var(--primary);
    animation: pulse 1s ease-in-out infinite;
  }
  .recorder .kbd {
    background: transparent;
    border: none;
    padding: 0;
    color: inherit;
    font-size: 12px;
  }
  @keyframes pulse {
    0%,
    100% {
      opacity: 0.35;
    }
    50% {
      opacity: 1;
    }
  }
</style>
