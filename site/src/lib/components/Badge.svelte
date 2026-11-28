<script lang="ts" module>
	export type Tone = 'add' | 'mod' | 'del' | 'off' | 'accent';

	const tones: Record<Tone, string> = {
		add: 'text-add bg-add-bg ring-add/20',
		mod: 'text-mod bg-mod-bg ring-mod/20',
		del: 'text-del bg-del-bg ring-del/20',
		off: 'text-ink-3 bg-sunk ring-line',
		accent: 'text-accent bg-accent-soft ring-accent/22'
	};
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';

	let { tone = 'off', children }: { tone?: Tone; children: Snippet } = $props();
</script>

<span
	class={[
		'inline-flex h-[22px] min-w-[60px] shrink-0 items-center justify-center gap-1.5 rounded-full px-2 font-mono text-[11px]/none font-medium whitespace-nowrap ring-1 ring-inset',
		tones[tone]
	]}
>
	{@render children()}
</span>
