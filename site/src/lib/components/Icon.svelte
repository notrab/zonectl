<script lang="ts" module>
	const icons = {
		prompt: '<path d="M3 4.5L6.5 8 3 11.5M8.5 11.5H13"/>',
		chevron: '<path d="M6 4l4 4-4 4"/>',
		copy: '<rect x="5" y="5" width="8.5" height="8.5" rx="2"/><path d="M10.5 5V3.5a1.5 1.5 0 0 0-1.5-1.5H3.5A1.5 1.5 0 0 0 2 3.5V9a1.5 1.5 0 0 0 1.5 1.5H5"/>',
		list: '<path d="M2.5 4h11M2.5 8h11M2.5 12h7"/>',
		pencil: '<path d="M10.5 2.5l3 3L6 13H3v-3z"/>',
		search: '<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5L14 14"/>',
		git: '<circle cx="4.5" cy="4" r="1.6"/><circle cx="4.5" cy="12" r="1.6"/><circle cx="11.5" cy="6.5" r="1.6"/><path d="M4.5 5.6v4.8M11.5 8.1c0 2-2 2.4-7 2.4"/>',
		check: '<path d="M3.5 8.5l3 3 6-7"/>',
		layers: '<path d="M8 2l6 3-6 3-6-3z"/><path d="M2 8l6 3 6-3M2 11l6 3 6-3"/>',
		key: '<circle cx="5.5" cy="10.5" r="3"/><path d="M7.7 8.3L13.5 2.5M11.5 4.5l1.5 1.5"/>',
		alert: '<circle cx="8" cy="8" r="5.5"/><path d="M8 5v3.5M8 11h.01"/>',
		shield: '<path d="M8 1.8l5.2 2.2v3.8c0 3-2.2 5.4-5.2 6.4-3-1-5.2-3.4-5.2-6.4V4z"/>',
		table: '<path d="M2.5 4h11M2.5 8h11M2.5 12h11M6 2.5v11"/>',
		github:
			'<path d="M8 1.5a6.5 6.5 0 0 0-2.05 12.67c.32.06.44-.14.44-.31v-1.1c-1.8.39-2.18-.87-2.18-.87-.3-.75-.72-.95-.72-.95-.59-.4.04-.39.04-.39.65.04 1 .67 1 .67.58 1 1.52.71 1.9.54.05-.42.22-.71.41-.87-1.44-.16-2.95-.72-2.95-3.2 0-.71.25-1.29.67-1.74-.07-.17-.29-.83.06-1.72 0 0 .55-.18 1.79.66a6.2 6.2 0 0 1 3.26 0c1.24-.84 1.79-.66 1.79-.66.35.89.13 1.55.06 1.72.42.45.67 1.03.67 1.74 0 2.49-1.52 3.04-2.96 3.2.23.2.44.6.44 1.2v1.78c0 .17.12.37.45.31A6.5 6.5 0 0 0 8 1.5z"/>'
	} as const;

	export type IconName = keyof typeof icons;
</script>

<script lang="ts">
	let {
		name,
		class: className = 'size-4',
		strokeWidth = 1.5
	}: { name: IconName; class?: string; strokeWidth?: number } = $props();

	const filled = $derived(name === 'github');
</script>

<svg
	class={className}
	viewBox="0 0 16 16"
	fill={filled ? 'currentColor' : 'none'}
	stroke={filled ? 'none' : 'currentColor'}
	stroke-width={strokeWidth}
	stroke-linecap="round"
	stroke-linejoin="round"
	aria-hidden="true"
>
	{@html icons[name]}
</svg>
