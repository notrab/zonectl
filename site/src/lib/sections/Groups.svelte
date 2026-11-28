<script lang="ts">
	import Badge from '../components/Badge.svelte';
	import Icon from '../components/Icon.svelte';
	import Points from '../components/Points.svelte';
	import SectionHead from '../components/SectionHead.svelte';
	import { clientDomains, groupPoints } from '../content';

	const clients = new Set(clientDomains.map((d) => d.group)).size;
	const row =
		'grid grid-cols-[minmax(0,1.3fr)_minmax(0,0.8fr)_auto] items-center gap-3 border-b border-line px-4 last:border-b-0';
</script>

<section id="groups" class="pt-6 pb-22">
	<div
		class="mx-auto grid max-w-280 items-center gap-8 px-4 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)] lg:gap-14"
	>
		<SectionHead icon="layers" label="Groups" title="Keep your domains apart from your clients'.">
			<p class="text-ink-2">
				Every domain belongs to a group: <code>personal</code>, or <code>client:acme</code> for each
				client. Filter any command by group, and <code>--group client</code> covers every client at once.
			</p>
			<Points items={groupPoints} />
		</SectionHead>

		<div class="min-w-0 overflow-hidden rounded-[14px] card">
			<div class="flex items-center justify-between gap-3 border-b border-line px-4 py-3.5">
				<div class="flex min-w-0 items-center gap-[11px]">
					<span class="grid size-8 shrink-0 place-items-center rounded-[9px] fill-accent">
						<Icon name="prompt" class="size-4" strokeWidth={1.6} />
					</span>
					<div class="min-w-0">
						<strong class="block truncate text-sm font-semibold tracking-[-0.01em]">
							zonectl domain list --group client
						</strong>
						<small class="block truncate font-mono text-xs/[1.3] text-ink-3">
							{clientDomains.length} domains · {clientDomains.length} registrars
						</small>
					</div>
				</div>
				<Badge tone="accent">{clients} clients</Badge>
			</div>
			<div
				class="{row} bg-sunk py-2.5 font-mono text-[11.5px]/none font-medium tracking-[0.04em] text-ink-3 uppercase"
			>
				<span>Domain</span><span>Provider</span><span>Group</span>
			</div>
			{#each clientDomains as d (d.domain)}
				<div class="{row} py-[11px] text-[13.5px]/[1.4]">
					<div class="min-w-0">
						<b class="block truncate font-medium">{d.domain}</b>
						<small class="block truncate font-mono text-xs/[1.3] text-ink-3">
							account {d.account}
						</small>
					</div>
					<span class={['text-[13px]', d.readOnly ? 'font-medium text-readonly' : 'text-ink-2']}>
						{d.provider}
					</span>
					<Badge tone="accent">{d.group}</Badge>
				</div>
			{/each}
		</div>
	</div>
</section>
