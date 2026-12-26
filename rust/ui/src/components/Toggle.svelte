<script lang="ts">
  interface Props {
    checked: boolean;
    onchange: (value: boolean) => void;
    label?: string;
    disabled?: boolean;
  }
  let { checked, onchange, label = '', disabled = false }: Props = $props();
</script>

<button
  type="button"
  class="toggle"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  {disabled}
  onclick={() => onchange(!checked)}
></button>
