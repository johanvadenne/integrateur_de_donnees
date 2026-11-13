<script lang="ts">
	import type { ModuleKind } from './catalog';

	let {
		type,
		title = undefined
	}: {
		type: ModuleKind;
		title?: string;
	} = $props();

	const PATHS: Record<ModuleKind, string> = {
		source:
			'M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm-1 14.5v-9l7 4.5-7 4.5z',
		target:
			'M19 3H5c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h14c1.1 0 2-.9 2-2V5c0-1.1-.9-2-2-2zm-7 14l-5-5 1.41-1.41L11 13.17V7h2v6.17l2.59-2.58L17 12l-5 5z',
		connection:
			'M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm-1 14.5v-9l7 4.5-7 4.5z',
		filter: 'M10 18h4v-2h-4v2zM3 6v2h18V6H3zm3 7h12v-2H6v2z',
		join: 'M17 7h-4v2h4c1.65 0 3 1.35 3 3s-1.35 3-3 3h-4v2h4c2.76 0 5-2.24 5-5s-2.24-5-5-5zM3 12c0 2.76 2.24 5 5 5h4v-2H8c-1.65 0-3-1.35-3-3s1.35-3 3-3h4V7H8c-2.76 0-5 2.24-5 5zm5.5 1.5h7v-3h-7v3z',
		transform:
			'M12 6v3l4-4-4-4v3c-4.42 0-8 3.58-8 8 0 1.57.46 3.03 1.24 4.26L6.7 14.8A5.87 5.87 0 0 1 6 12c0-3.31 2.69-6 6-6zm6.76 1.74L17.3 9.2c.44.84.7 1.79.7 2.8 0 3.31-2.69 6-6 6v-3l-4 4 4 4v-3c4.42 0 8-3.58 8-8 0-1.57-.46-3.03-1.24-4.26z',
		script:
			'M9.4 16.6 4.8 12l4.6-4.6L8 6l-6 6 6 6 1.4-1.4zm5.2 0 4.6-4.6-4.6-4.6L16 6l6 6-6 6-1.4-1.4z',
		switch:
			'M8 8h4v2H8V8zm0 4h8v2H8v-2zm0 4h6v2H8v-2zM4 4h16v16H4V4zm2 2v12h12V6H6z',
		aggregate:
			'M4 9h4v11H4V9zm6-5h4v16h-4V4zm6 8h4v8h-4v-8z',
		sort: 'M3 18h6v-2H3v2zM3 6v2h18V6H3zm0 7h12v-2H3v2z',
		deduplicate:
			'M7 7h10v2H7V7zm0 4h10v2H7v-2zm0 4h7v2H7v-2zM3 5v14c0 1.1.9 2 2 2h10l4-4V5c0-1.1-.9-2-2-2H5c-1.1 0-2 .9-2 2z',
		if_else:
			'M9 8l-4 4 4 4v-3h3.5c1.93 0 3.5 1.57 3.5 3.5S14.43 20 12.5 20H11v2h1.5c3.03 0 5.5-2.47 5.5-5.5S15.53 11 12.5 11H9V8zm6 0l4 4-4 4v-3h-1.5C10.57 13 9 14.57 9 16.5S10.57 20 12.5 20H14v2h-1.5C9.47 22 7 19.53 7 16.5S9.47 11 12.5 11H15V8z'
	};
</script>

<svg
	class="mod-icon"
	viewBox="0 0 24 24"
	aria-hidden={title ? undefined : 'true'}
	aria-label={title}
	role={title ? 'img' : undefined}
>
	<path fill="currentColor" d={PATHS[type] ?? PATHS.source} />
</svg>

<style>
	.mod-icon {
		width: 1.1rem;
		height: 1.1rem;
		display: block;
		flex-shrink: 0;
	}
</style>
