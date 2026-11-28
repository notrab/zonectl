<script lang="ts">
	import Badge, { type Tone } from '../components/Badge.svelte';
	import SectionHead from '../components/SectionHead.svelte';

	type Line = { text: string; tag: string; tone: Tone };

	const tiles: { title: string; body: string; wide?: boolean; lines?: Line[] }[] = [
		{
			title: 'A plan before every write',
			body: 'Every change shows what it will add, change and remove, then asks. <code>--yes</code> skips the question in scripts.',
			wide: true,
			lines: [
				{ text: '+ www CNAME = edge.host.net', tag: 'create', tone: 'add' },
				{ text: '~ @ A 198.51.100.9 → 203.0.113.10', tag: 'update', tone: 'mod' },
				{ text: '- old TXT = verify-123', tag: 'delete', tone: 'del' }
			]
		},
		{
			title: 'Mistakes caught before the request',
			body: 'A CNAME at the apex, a CNAME beside other records, or a malformed address fails locally with a hint.',
			wide: true,
			lines: [
				{ text: 'CNAME @ → shop.example.net', tag: 'use ALIAS', tone: 'del' },
				{ text: 'A @ 203.0.113.300', tag: 'not IPv4', tone: 'del' },
				{ text: 'MX @ mail.example.com', tag: 'needs priority', tone: 'del' }
			]
		},
		{
			title: "Hands off what you didn't mention",
			body: 'Nameservers, SOA, Route 53 aliases and bunny.net pull zone records are shown but never changed.'
		},
		{
			title: 'Pruning stays narrow',
			body: '<code>--prune</code> only removes records of the types in your file. <code>--prune-all</code> is there when you mean it.'
		},
		{
			title: 'JSON when you need it',
			body: 'Add <code>--json</code> to lists, records, searches and plans to script them, pipe them into <code>jq</code> or hand them to an agent.'
		}
	];
</script>

<section id="safe" class="pt-6 pb-22">
	<div class="mx-auto max-w-280 px-4">
		<div class="mb-10">
			<SectionHead
				center
				icon="shield"
				label="Careful by default"
				title="It's a client's DNS. It should be hard to break."
			/>
		</div>
		<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-6">
			{#each tiles as tile (tile.title)}
				<div
					class={[
						'grid grid-rows-[auto_1fr] gap-5 overflow-hidden rounded-[18px] p-[22px] card transition-[transform,box-shadow] duration-250 motion-safe:hover:-translate-y-[3px]',
						tile.wide ? 'lg:col-span-3' : 'lg:col-span-2'
					]}
				>
					<div class="grid gap-1.5">
						<h3 class="font-semibold tracking-[-0.015em]">{tile.title}</h3>
						<p class="text-[14.5px] text-ink-2">{@html tile.body}</p>
					</div>
					{#if tile.lines}
						<div class="grid min-w-0 gap-2 self-end rounded-xl bg-sunk p-3 inset-line">
							{#each tile.lines as line (line.text)}
								<div
									class="flex min-w-0 items-center justify-between gap-2.5 rounded-[9px] px-2.5 py-2 font-mono text-xs/[1.3] raised"
								>
									<span class="min-w-0 truncate">{line.text}</span>
									<Badge tone={line.tone}>{line.tag}</Badge>
								</div>
							{/each}
						</div>
					{/if}
				</div>
			{/each}
		</div>
	</div>
</section>
