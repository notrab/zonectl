<script lang="ts">
	import Icon from '../components/Icon.svelte';
	import { nav, repo } from '../content';
</script>

<nav
	class="sticky top-0 z-20 bg-canvas/80 shadow-[0_1px_0_var(--line)] backdrop-blur-[14px] backdrop-saturate-150"
>
	<div class="mx-auto flex h-16 max-w-280 items-center justify-between gap-4 px-4">
		<a href="#top" class="flex items-center gap-2.5 text-[17px] font-semibold tracking-[-0.03em]">
			<span class="grid size-[26px] place-items-center rounded-lg fill-accent">
				<Icon name="prompt" class="size-[15px]" strokeWidth={1.6} />
			</span>
			zonectl
		</a>
		<div class="flex items-center gap-0.5">
			{#each nav as link (link.href)}
				<a
					href={link.href}
					class="hidden rounded-lg px-[11px] py-1.5 text-sm text-ink-2 hover:bg-sunk hover:text-ink md:inline-block"
				>
					{link.label}
				</a>
			{/each}
			<a
				href={repo}
				class="ml-2 inline-flex h-8 items-center gap-2 rounded-lg px-3 text-[13px] font-medium whitespace-nowrap btn-dark transition-[filter] active:translate-y-px"
			>
				<Icon name="github" class="size-3.5" />
				Star on GitHub
			</a>
		</div>
	</div>
</nav>
