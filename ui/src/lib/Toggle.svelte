<script lang="ts">
  let {
    on,
    label,
    onchange,
    disabled = false,
  }: { on: boolean; label: string; onchange: (on: boolean) => void; disabled?: boolean } = $props();
</script>

<button
  class="toggle"
  class:checked={on}
  role="switch"
  aria-checked={on}
  aria-label={label}
  {disabled}
  onclick={() => onchange(!on)}
  tabindex="-1"
>
  <span class="knob"></span>
</button>

<style>
  .toggle {
    width: 40px;
    min-height: 0;
    height: 22px;
    padding: 0;
    border-radius: 11px;
    background: var(--surface-3);
    position: relative;
    flex: none;
  }
  .toggle:hover:not(:disabled) {
    background: #2b2f36;
  }
  .toggle.checked,
  .toggle.checked:hover:not(:disabled) {
    background: var(--accent);
  }
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text);
    transition: transform 0.12s;
  }
  .checked .knob {
    transform: translateX(18px);
    background: var(--on-accent);
  }
</style>
