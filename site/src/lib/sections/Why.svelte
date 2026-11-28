<script lang="ts">
	import SectionHead from '../components/SectionHead.svelte';
	import { pains } from '../content';
</script>

<section id="why" class="py-22">
	<div class="mx-auto max-w-280 px-4">
		<div class="mb-10">
			<SectionHead
				center
				icon="prompt"
				label="Why it exists"
				title="Moving every domain to one place is the right answer. It's rarely an option."
			/>
		</div>
		<div class="grid gap-4 md:grid-cols-3">
			{#each pains as pain, i (pain.title)}
				<div class="grid content-start gap-2.5 rounded-[18px] p-[22px] card">
					<span class="font-mono text-xs/none font-medium text-ink-3">
						{String(i + 1).padStart(2, '0')}
					</span>
					<h3 class="font-semibold tracking-[-0.015em]">{pain.title}</h3>
					<p class="text-[14.5px] text-ink-2">{@html pain.body}</p>
				</div>
			{/each}
		</div>
	</div>
</section>
