<script lang="ts">
	/** Profil utilisateur : gabarit minimal (rail + contenu), hors des 3 espaces. */
	import { onMount } from 'svelte';

	import SpaceRail from '$lib/components/SpaceRail.svelte';
	import Toasts from '$lib/components/Toasts.svelte';
	import { ensureReady } from '$lib/guard';

	let { children } = $props();
	let ready = $state(false);

	onMount(async () => {
		ready = await ensureReady();
	});
</script>

{#if ready}
	<div class="flex h-screen overflow-hidden bg-neutral-50 text-neutral-900">
		<SpaceRail />
		<main class="flex-1 overflow-auto p-6">
			{@render children()}
		</main>
		<Toasts />
	</div>
{:else}
	<div class="flex min-h-screen items-center justify-center text-sm text-neutral-400">…</div>
{/if}
