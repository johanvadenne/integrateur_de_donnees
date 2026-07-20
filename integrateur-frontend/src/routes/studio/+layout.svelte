<script lang="ts">
	/**
	 * Studio (refonte UX phase 1) : l'atelier de construction, plein écran.
	 * Barre supérieure : contexte + onglets des templates ouverts.
	 */
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';

	import ContextSelects from '$lib/components/ContextSelects.svelte';
	import SpaceRail from '$lib/components/SpaceRail.svelte';
	import Toasts from '$lib/components/Toasts.svelte';
	import { ensureReady } from '$lib/guard';
	import { t } from '$lib/i18n';
	import { currentWorkspace } from '$lib/stores/context';
	import { wsTint } from '$lib/stores/prefs';
	import { closeTab, loadTabs, openTabs } from '$lib/stores/tabs';

	let { children } = $props();
	let ready = $state(false);

	onMount(async () => {
		ready = await ensureReady();
	});

	// Recharge les onglets quand le workspace change
	$effect(() => {
		const ws = $currentWorkspace;
		if (ws) loadTabs(ws.id);
	});

	const activeTemplateId = $derived(
		page.url.pathname.startsWith('/studio/t/') ? page.params.id : null
	);

	function close(event: MouseEvent, id: string) {
		event.preventDefault();
		event.stopPropagation();
		const next = closeTab(id);
		if (activeTemplateId === id) {
			goto(next ? `/studio/t/${next.id}` : '/studio');
		}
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
			<!-- Barre supérieure : contexte + onglets -->
			<header class="flex items-stretch gap-2 border-b border-neutral-200 bg-white pr-3 pl-3">
				<div class="flex items-center gap-2 py-2">
					<ContextSelects />
				</div>
				<div class="mx-1 my-2 w-px bg-neutral-200"></div>

				<nav class="flex min-w-0 flex-1 items-end gap-0.5 overflow-x-auto">
					<a
						href="/studio"
						class="mb-0 flex items-center rounded-t-lg border border-b-0 px-3 py-1.5 text-xs transition {page
							.url.pathname === '/studio'
							? 'border-neutral-200 bg-neutral-50 font-medium'
							: 'border-transparent text-neutral-400 hover:text-neutral-600'}"
					>
						{$t('studio.home_tab')}
					</a>
					{#each $openTabs as tab (tab.id)}
						<a
							href="/studio/t/{tab.id}"
							class="group flex max-w-44 items-center gap-1.5 rounded-t-lg border border-b-0 px-3 py-1.5 text-xs transition {activeTemplateId ===
							tab.id
								? 'border-neutral-200 bg-neutral-50 font-medium'
								: 'border-transparent text-neutral-500 hover:text-neutral-700'}"
							title={tab.name}
						>
							<span class="truncate">{tab.name}</span>
							<button
								class="rounded px-0.5 text-neutral-300 group-hover:text-neutral-500 hover:!text-red-500"
								onclick={(e) => close(e, tab.id)}
								title={$t('studio.close_tab')}
							>
								×
							</button>
						</a>
					{/each}
				</nav>
			</header>

			<main class="min-h-0 flex-1">
				{@render children()}
			</main>
		</div>
		<Toasts />
	</div>
{:else}
	<div class="flex min-h-screen items-center justify-center text-sm text-neutral-400">…</div>
{/if}
