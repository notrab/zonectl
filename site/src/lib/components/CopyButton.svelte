<script lang="ts">
	import Icon from './Icon.svelte';
	import { copy } from '../toast.svelte';

	let {
		command,
		variant = 'accent',
		icon = true
	}: { command: string; variant?: 'accent' | 'light'; icon?: boolean } = $props();
</script>

<button
	type="button"
	class={[
		'inline-flex h-10 max-w-full cursor-pointer items-center justify-center gap-2 rounded-[10px] px-4 font-mono text-[13px] font-medium whitespace-nowrap transition-[filter,box-shadow,transform] duration-150 active:translate-y-px',
		variant === 'accent' ? 'btn-accent' : 'btn-light'
	]}
	onclick={() => copy(command)}
	aria-label="Copy {command}"
>
	<span class="opacity-55">$</span>
	<span class="truncate">{command}</span>
	{#if icon}<Icon name="copy" class="size-3.5 shrink-0" />{/if}
</button>
