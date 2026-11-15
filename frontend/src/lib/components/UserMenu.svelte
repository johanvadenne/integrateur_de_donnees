<script lang="ts">
	import { goto } from '$app/navigation';
	import { tick } from 'svelte';

	import { logout, user } from '#lib/stores/auth.js';

	let open = $state(false);
	let root: HTMLDivElement | undefined = $state();
	let menuEl: HTMLDivElement | undefined = $state();
	let avatarBtn: HTMLButtonElement | undefined = $state();

	const initials = $derived.by(() => {
		const name = $user?.display_name?.trim() || $user?.email || '?';
		const parts = name.split(/\s+/).filter(Boolean);
		if (parts.length >= 2) {
			return (parts[0][0] + parts[1][0]).toUpperCase();
		}
		return name.slice(0, 2).toUpperCase();
	});

	function toggle(e: MouseEvent) {
		e.stopPropagation();
		open = !open;
	}

	function close() {
		open = false;
	}

	function onDocClick(e: MouseEvent) {
		if (!open || !root) return;
		if (!root.contains(e.target as Node)) close();
	}

	function goProfile() {
		close();
		goto('/settings?section=profile');
	}

	function goDocs() {
		close();
		goto('/docs');
	}

	function goEnvironments() {
		close();
		goto('/onboarding');
	}

	function doLogout() {
		close();
		logout();
		goto('/login');
	}

	$effect(() => {
		if (!open) return;

		function onKeydown(e: KeyboardEvent) {
			if (e.key === 'Escape') {
				e.preventDefault();
				close();
				avatarBtn?.focus();
				return;
			}
			if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
			const items = menuEl?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]');
			if (!items?.length) return;
			e.preventDefault();
			const arr = [...items];
			const active = document.activeElement as HTMLButtonElement | null;
			const idx = active ? arr.indexOf(active) : -1;
			const delta = e.key === 'ArrowDown' ? 1 : -1;
			const next = idx < 0 ? (e.key === 'ArrowDown' ? 0 : arr.length - 1) : (idx + delta + arr.length) % arr.length;
			arr[next]?.focus();
		}

		window.addEventListener('keydown', onKeydown);

		let cancelled = false;
		void tick().then(() => {
			if (cancelled) return;
			menuEl?.querySelector<HTMLButtonElement>('[role="menuitem"]')?.focus();
		});

		return () => {
			cancelled = true;
			window.removeEventListener('keydown', onKeydown);
		};
	});
</script>

<svelte:window onclick={onDocClick} />

<div class="user-menu" bind:this={root}>
	<button
		type="button"
		class="avatar"
		bind:this={avatarBtn}
		aria-haspopup="menu"
		aria-expanded={open}
		aria-label="Menu profil"
		onclick={toggle}
	>
		<span>{initials}</span>
	</button>
	{#if open}
		<div class="menu" role="menu" bind:this={menuEl}>
			<button type="button" role="menuitem" onclick={goProfile}>Profil</button>
			<button type="button" role="menuitem" onclick={goDocs}>Documentation</button>
			<button type="button" role="menuitem" onclick={goEnvironments}>Environnements</button>
			<button type="button" role="menuitem" class="danger" onclick={doLogout}>Déconnexion</button>
		</div>
	{/if}
</div>

<style>
	.user-menu {
		position: relative;
	}

	.avatar {
		width: 2.35rem;
		height: 2.35rem;
		border-radius: 999px;
		border: 1px solid var(--line);
		background: color-mix(in srgb, var(--accent) 14%, #fffdf8);
		color: var(--accent);
		font-weight: 700;
		font-size: 0.78rem;
		letter-spacing: 0.02em;
		cursor: pointer;
		display: grid;
		place-items: center;
		padding: 0;
	}

	.avatar:hover {
		border-color: color-mix(in srgb, var(--accent) 40%, var(--line));
		background: color-mix(in srgb, var(--accent) 22%, #fffdf8);
	}

	.menu {
		position: absolute;
		right: 0;
		top: calc(100% + 0.4rem);
		min-width: 10.5rem;
		display: grid;
		gap: 0.15rem;
		padding: 0.35rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: #fffdf8;
		box-shadow: var(--shadow);
		z-index: 40;
	}

	.menu button {
		border: 0;
		background: transparent;
		text-align: left;
		padding: 0.55rem 0.7rem;
		border-radius: 8px;
		cursor: pointer;
		color: var(--ink);
	}

	.menu button:hover {
		background: color-mix(in srgb, var(--accent) 10%, transparent);
	}

	.menu .danger {
		color: var(--danger);
	}
</style>
