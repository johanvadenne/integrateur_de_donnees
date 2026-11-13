<script lang="ts">
	import '../app.css';
	import favicon from '$lib/assets/favicon.svg';
	import { user } from '$lib/stores/auth';
	import { initTheme, syncThemeFromAccount } from '$lib/stores/theme';

	let { children } = $props();

	initTheme();

	// Aligne le thème sur la préférence du compte au login (sauf choix local explicite)
	$effect(() => {
		syncThemeFromAccount($user?.theme);
	});
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
</svelte:head>

{@render children()}
