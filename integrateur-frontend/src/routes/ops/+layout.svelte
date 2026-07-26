<script lang="ts">
	/** Supervision (refonte UX) : le poste de pilotage de l'exploitation. */
	import { onMount } from 'svelte';
	import { page } from '$app/state';

	import ContextSelects from '$lib/components/ContextSelects.svelte';
	import SpaceRail from '$lib/components/SpaceRail.svelte';
	import Toasts from '$lib/components/Toasts.svelte';
	import { ensureReady } from '$lib/guard';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import { wsTint } from '$lib/stores/prefs';

	let { children } = $props();
	let ready = $state(false);

	onMount(async () => {
		ready = await ensureReady();
	});

	const nav = [
		{ href: '/ops', key: 'ops.overview' },
		{ href: '/ops/executions', key: 'nav.executions' },
		{ href: '/ops/logs', key: 'nav.logs' },
		{ href: '/ops/schedule', key: 'nav.schedule' },
		{ href: '/ops/stats', key: 'nav.stats' }
	];

	function isActive(href: string): boolean {
		return href === '/ops' ? page.url.pathname === '/ops' : page.url.pathname.startsWith(href);
	}
</script>

{#if ready}
	<!-- Teinte subtile aux couleurs du workspace (retour test, désactivable) -->
	<div
		class="flex h-screen overflow-hidden bg-neutral-50 text-neutral-900"
		style={$wsTint && $currentWorkspace?.color
			? `background: color-mix(in srgb, var(--color-neutral-50) 93%, ${$currentWorkspace.color} 7%)`
			: ''}
	>
		<SpaceRail />
		<div class="flex min-w-0 flex-1 flex-col">
			<!-- Sélecteurs org/workspace toujours en haut à gauche (retour test) -->
			<header class="flex items-center gap-3 border-b border-neutral-200 bg-white px-4 py-2">
				<ContextSelects />
				<div class="h-6 w-px bg-neutral-200"></div>
				<nav class="flex gap-1">
					{#each nav as item (item.href)}
						<a
							href={item.href}
							class="rounded-lg px-3 py-1.5 text-sm transition {isActive(item.href)
								? 'bg-neutral-100 font-medium'
								: 'text-neutral-500 hover:bg-neutral-50'}"
						>
							{$t(item.key)}
						</a>
					{/each}
				</nav>
			</header>
			<main class="flex-1 overflow-auto p-6">
				{@render children()}
			</main>
		</div>
		<Toasts />
	</div>
{:else}
	<div class="flex min-h-screen items-center justify-center text-sm text-neutral-400">…</div>
{/if}
