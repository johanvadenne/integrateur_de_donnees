<script lang="ts">
	/**
	 * Rail de navigation (refonte UX) : commutateur entre les trois espaces
	 * d'intention — Studio (construire), Supervision (opérer), Administration.
	 */
	import { goto } from '$app/navigation';
	import { page } from '$app/state';

	import { icon as svgIcon } from '$lib/icons';
	import { locale, t } from '$lib/i18n';
	import { logout, user } from '$lib/stores/auth';
	import { currentOrg } from '$lib/stores/context';
	import { wsTint } from '$lib/stores/prefs';
	import { theme, toggleTheme } from '$lib/stores/theme';
	import CommandPalette from './CommandPalette.svelte';
	import NotificationBell from './NotificationBell.svelte';

	// Icônes « métier » (retour test 05) : Studio = création, Supervision =
	// activité temps réel, Admin = réglages.
	const spaces = [
		{ href: '/studio', icon: 'pen-tool', key: 'space.studio' },
		{ href: '/ops', icon: 'activity', key: 'space.ops' },
		{ href: '/admin', icon: 'sliders', key: 'space.admin' }
	];

	let userMenu = $state(false);

	function isActive(href: string): boolean {
		return page.url.pathname === href || page.url.pathname.startsWith(href + '/');
	}

	async function signOut() {
		await logout();
		goto('/login');
	}
</script>

<aside
	class="flex w-[4.5rem] shrink-0 flex-col items-center gap-1 border-r border-neutral-200 bg-white py-3"
>
	<!-- Logo : celui de l'organisation si défini (retour test), sinon la marque.
	     Agrandi (retour test 05) pour mieux ancrer la marque au-dessus des espaces. -->
	{#if $currentOrg?.logo}
		<img
			src={$currentOrg.logo}
			alt={$currentOrg.name}
			title={$currentOrg.name}
			class="mb-3 h-10 w-10 rounded-lg object-contain select-none"
		/>
	{:else}
		<span class="mb-3 text-3xl leading-none select-none" title={$t('app.title')}>◆</span>
	{/if}

	{#each spaces as space (space.href)}
		<a
			href={space.href}
			title={$t(space.key)}
			class="space-icon flex w-full flex-col items-center gap-0.5 rounded-xl px-1 py-1.5 transition {isActive(
				space.href
			)
				? 'bg-indigo-600 text-white'
				: 'text-neutral-400 hover:bg-neutral-100 hover:text-neutral-700'}"
		>
			<span class="flex h-8 w-8 items-center justify-center">
				{@html svgIcon(space.icon) ?? ''}
			</span>
			<span class="max-w-full truncate text-[10px] leading-tight font-medium">
				{$t(space.key)}
			</span>
		</a>
	{/each}

	<div class="flex-1"></div>

	<NotificationBell />

	<div class="relative mt-1">
		<button
			class="flex h-9 w-9 items-center justify-center rounded-full bg-indigo-600 text-sm font-semibold text-white"
			title={$user?.display_name}
			onclick={() => (userMenu = !userMenu)}
		>
			{($user?.display_name ?? '?').slice(0, 1).toUpperCase()}
		</button>
		{#if userMenu}
			<div
				class="absolute bottom-0 left-12 z-30 w-48 rounded-xl border border-neutral-200 bg-white p-1 text-sm shadow-lg"
			>
				<p class="truncate px-3 py-1.5 text-xs text-neutral-400">{$user?.email}</p>
				<a
					href="/profile"
					class="block w-full rounded-lg px-3 py-1.5 text-left hover:bg-neutral-50"
					onclick={() => (userMenu = false)}
				>
					{$t('nav.profile')}
				</a>
				<button
					class="w-full rounded-lg px-3 py-1.5 text-left hover:bg-neutral-50"
					onclick={() => {
						locale.set($locale === 'fr' ? 'en' : 'fr');
						userMenu = false;
					}}
				>
					{$locale === 'fr' ? 'English' : 'Français'}
				</button>
				<button
					class="flex w-full items-center justify-between rounded-lg px-3 py-1.5 text-left hover:bg-neutral-50"
					onclick={toggleTheme}
				>
					<span>{$t($theme === 'dark' ? 'theme.light' : 'theme.dark')}</span>
					<span>{$theme === 'dark' ? '☀' : '☾'}</span>
				</button>
				<button
					class="flex w-full items-center justify-between rounded-lg px-3 py-1.5 text-left hover:bg-neutral-50"
					onclick={() => wsTint.update((v) => !v)}
				>
					<span>{$t('prefs.ws_tint')}</span>
					<span>{$wsTint ? '☑' : '☐'}</span>
				</button>
				<button
					class="w-full rounded-lg px-3 py-1.5 text-left text-red-600 hover:bg-red-50"
					onclick={signOut}
				>
					{$t('auth.logout')}
				</button>
			</div>
		{/if}
	</div>
</aside>

<CommandPalette />

<style>
	.space-icon :global(svg) {
		width: 20px;
		height: 20px;
	}
</style>
