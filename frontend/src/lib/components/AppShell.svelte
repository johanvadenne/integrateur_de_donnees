<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { Snippet } from 'svelte';

	import OpenFlowTabs from '#lib/components/OpenFlowTabs.svelte';
	import UserMenu from '#lib/components/UserMenu.svelte';
	import { user } from '#lib/stores/auth.js';
	import { environment } from '#lib/stores/context.js';
	import { warmFlowEditor } from '#lib/stores/openFlows.js';

	let { children }: { children: Snippet } = $props();

	const pathname = $derived(page.url.pathname);
	const bare = $derived(
		pathname.startsWith('/login') || pathname.startsWith('/onboarding')
	);
	const showChrome = $derived(!!($user && $environment) && !bare);

	/** Studio = board `/` uniquement ; l’éditeur de mapping (`/flows/…`) n’active pas le rail. */
	const studioActive = $derived(pathname === '/');
	const opsActive = $derived(pathname.startsWith('/ops'));
	const settingsActive = $derived(
		pathname.startsWith('/settings') || pathname.startsWith('/profile')
	);

	$effect(() => {
		if (
			$user &&
			$environment &&
			(studioActive || pathname.startsWith('/flows'))
		) {
			void warmFlowEditor();
		}
	});
</script>

{#if showChrome}
	<div class="shell">
		<a class="skip-link" href="#main-content">Aller au contenu</a>
		<nav class="rail" aria-label="Intentions">
			<button
				type="button"
				class="rail-btn"
				class:active={studioActive}
				title="Studio"
				aria-label="Studio"
				aria-current={studioActive ? 'page' : undefined}
				onclick={() => goto('/')}
			>
				<svg viewBox="0 0 24 24" aria-hidden="true"
					><path
						fill="currentColor"
						d="M3 3h8v8H3V3zm10 0h8v8h-8V3zM3 13h8v8H3v-8zm10 0h8v8h-8v-8z"
					/></svg
				>
				<span class="rail-label">Studio</span>
			</button>
			<button
				type="button"
				class="rail-btn"
				class:active={opsActive}
				title="Ops"
				aria-label="Ops"
				aria-current={opsActive ? 'page' : undefined}
				onclick={() => goto('/ops/executions')}
			>
				<svg viewBox="0 0 24 24" aria-hidden="true"
					><path
						fill="currentColor"
						d="M3 13h2v-2H3v2zm0 4h2v-2H3v2zm0-8h2V7H3v2zm4 4h14v-2H7v2zm0 4h14v-2H7v2zM7 7v2h14V7H7z"
					/></svg
				>
				<span class="rail-label">Ops</span>
			</button>
			<button
				type="button"
				class="rail-btn"
				class:active={settingsActive}
				title="Paramètres"
				aria-label="Paramètres"
				aria-current={settingsActive ? 'page' : undefined}
				onclick={() => goto('/settings')}
			>
				<svg viewBox="0 0 24 24" aria-hidden="true"
					><path
						fill="currentColor"
						d="M19.14 12.94c.04-.31.06-.63.06-.94s-.02-.63-.06-.94l2.03-1.58a.49.49 0 0 0 .12-.61l-1.92-3.32a.49.49 0 0 0-.59-.22l-2.39.96a7.2 7.2 0 0 0-1.63-.94l-.36-2.54A.49.49 0 0 0 14 2h-4a.49.49 0 0 0-.49.42l-.36 2.54c-.59.24-1.13.56-1.63.94l-2.39-.96a.49.49 0 0 0-.59.22L2.63 8.87a.49.49 0 0 0 .12.61l2.03 1.58c-.04.31-.06.63-.06.94s.02.63.06.94l-2.03 1.58a.49.49 0 0 0-.12.61l1.92 3.32c.14.24.43.34.68.22l2.39-.96c.5.38 1.04.7 1.63.94l.36 2.54c.05.24.24.42.49.42h4c.24 0 .44-.17.49-.42l.36-2.54c.59-.24 1.13-.56 1.63-.94l2.39.96c.25.1.54 0 .68-.22l1.92-3.32a.49.49 0 0 0-.12-.61l-2.01-1.58zM12 15.6A3.6 3.6 0 1 1 12 8.4a3.6 3.6 0 0 1 0 7.2z"
					/></svg
				>
				<span class="rail-label">Réglages</span>
			</button>
		</nav>

		<div class="column">
			<header class="shell-top">
				<div class="identity">
					<p class="brand">BorderFlow</p>
					{#if $environment}
						<p class="env-name">{$environment.name}</p>
					{/if}
				</div>
				<div class="shell-actions">
					<UserMenu />
				</div>
			</header>

			<OpenFlowTabs />

			<main id="main-content" class="shell-body">
				{@render children()}
			</main>
		</div>
	</div>
{:else}
	{@render children()}
{/if}

<style>
	.shell {
		display: flex;
		height: 100vh;
		height: 100dvh;
		overflow: hidden;
		background: var(--paper);
		position: relative;
	}

	.rail {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: 0.35rem;
		width: 3.6rem;
		padding: 0.65rem 0.35rem;
		border-right: 1px solid var(--line);
		background: color-mix(in srgb, var(--surface) 92%, var(--paper-deep));
		flex-shrink: 0;
	}

	.rail-btn {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.2rem;
		border: 0;
		background: transparent;
		color: var(--ink-muted);
		cursor: pointer;
		padding: 0.55rem 0.2rem;
		border-radius: 10px;
	}

	.rail-btn svg {
		width: 1.35rem;
		height: 1.35rem;
	}

	.rail-label {
		font-size: 0.62rem;
		font-weight: 600;
		letter-spacing: 0.01em;
		line-height: 1;
	}

	.rail-btn:hover {
		background: color-mix(in srgb, var(--accent) 10%, transparent);
		color: var(--ink);
	}

	.rail-btn.active {
		background: color-mix(in srgb, var(--accent) 16%, transparent);
		color: var(--accent);
	}

	.column {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		min-height: 0;
	}

	.shell-top {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		padding: 0.65rem clamp(0.85rem, 2vw, 1.5rem);
		border-bottom: 1px solid var(--line);
		background: color-mix(in srgb, var(--surface) 88%, transparent);
		flex-shrink: 0;
	}

	.identity {
		min-width: 0;
	}

	.brand {
		margin: 0;
		font-family: var(--font-display);
		font-weight: 800;
		font-size: 1.15rem;
		letter-spacing: -0.03em;
	}

	.env-name {
		margin: 0.1rem 0 0;
		color: var(--ink-muted);
		font-size: 0.85rem;
	}

	.shell-actions {
		display: flex;
		align-items: center;
		gap: 0.45rem;
	}

	.shell-body {
		flex: 1;
		min-height: 0;
		position: relative;
		overflow: hidden;
	}
</style>
