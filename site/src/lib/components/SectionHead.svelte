<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon, { type IconName } from './Icon.svelte';

	let {
		label,
		icon,
		title,
		center = false,
		tone = 'default',
		children
	}: {
		label: string;
		icon?: IconName;
		title: string;
		center?: boolean;
		tone?: 'default' | 'band';
		children?: Snippet;
	} = $props();
</script>

<div
	class={[
		'grid max-w-160 grid-cols-[minmax(0,1fr)] gap-4',
		center && 'mx-auto justify-items-center text-center'
	]}
>
	<span
		class={[
			'inline-flex items-center gap-2 text-[13px]/none font-medium',
			tone === 'band' ? 'text-[#7fe3c2]' : 'text-accent'
		]}
	>
		{#if icon}<Icon name={icon} class="size-[15px]" strokeWidth={1.6} />{/if}
		{label}
	</span>
	<h2 class="text-[clamp(30px,4vw,44px)]/[1.06] font-semibold tracking-[-0.03em]">{title}</h2>
	{@render children?.()}
</div>
