<script lang="ts">
	import CodeWindow from '../components/CodeWindow.svelte';
	import Points from '../components/Points.svelte';
	import SectionHead from '../components/SectionHead.svelte';
	import { noApiPoints } from '../content';
	import { noApi } from '../samples';
</script>

<section id="no-api" class="pt-6 pb-22">
	<div
		class="mx-auto grid max-w-280 items-center gap-8 px-4 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)] lg:gap-14"
	>
		<SectionHead
			icon="alert"
			label="Registrars without an API"
			title="Stuck at 123-reg? It still goes in the list."
		>
			<p class="text-ink-2">
				Some registrars have no DNS API at all. zonectl can't change those for you, but it doesn't
				pretend they don't exist either.
			</p>
			<Points items={noApiPoints} />
		</SectionHead>

		<CodeWindow class="min-w-0" title="quill.co · 123-reg" code={noApi} />
	</div>
</section>
