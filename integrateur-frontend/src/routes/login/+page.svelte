<script lang="ts">
	import { goto } from '$app/navigation';

	import { t } from '$lib/i18n';
	import { login, register } from '$lib/stores/auth';
	import { getBaseUrl, isDesktop, setBaseUrl } from '$lib/stores/instance';

	let mode = $state<'login' | 'register'>('login');
	let email = $state('');
	let password = $state('');
	let passwordConfirm = $state('');
	let displayName = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	// Desktop (Tauri) : l'app est un client d'une instance distante (T-146)
	const desktop = isDesktop();
	let serverUrl = $state(getBaseUrl() || 'http://localhost:8081');

	/** Jauge de complexité (retour test) : 0-4 selon longueur et variété. */
	function passwordScore(value: string): number {
		if (!value) return 0;
		let score = 0;
		if (value.length >= 10) score += 1;
		if (value.length >= 14) score += 1;
		if (/[a-z]/.test(value) && /[A-Z]/.test(value)) score += 1;
		if (/\d/.test(value)) score += 0.5;
		if (/[^a-zA-Z0-9]/.test(value)) score += 0.5;
		return Math.min(4, Math.floor(score));
	}
	const strength = $derived(passwordScore(password));
	const strengthLabels = ['too_weak', 'weak', 'fair', 'good', 'strong'];
	const strengthColors = ['#ef4444', '#f97316', '#eab308', '#84cc16', '#22c55e'];
	const confirmMismatch = $derived(
		mode === 'register' && passwordConfirm.length > 0 && password !== passwordConfirm
	);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		error = null;
		if (mode === 'register') {
			if (password !== passwordConfirm) {
				error = $t('auth.password_mismatch');
				return;
			}
			if (strength < 2) {
				error = $t('auth.password_too_weak');
				return;
			}
		}
		busy = true;
		if (desktop) setBaseUrl(serverUrl);
		const failure =
			mode === 'login'
				? await login(email, password)
				: await register(email, password, displayName);
		busy = false;
		if (failure) {
			error = failure;
		} else {
			goto('/');
		}
	}
</script>

<main class="flex min-h-screen items-center justify-center bg-neutral-50 px-4">
	<div class="w-full max-w-sm">
		<h1 class="mb-1 text-center text-2xl font-semibold text-neutral-900">
			{$t('app.title')}
		</h1>
		<p class="mb-8 text-center text-sm text-neutral-500">{$t('app.tagline')}</p>

		<form
			onsubmit={submit}
			class="space-y-4 rounded-xl border border-neutral-200 bg-white p-6 shadow-sm"
		>
			<div class="flex rounded-lg bg-neutral-100 p-1 text-sm">
				<button
					type="button"
					class="flex-1 rounded-md py-1.5 transition {mode === 'login'
						? 'bg-white font-medium shadow-sm'
						: 'text-neutral-500'}"
					onclick={() => (mode = 'login')}
				>
					{$t('auth.login')}
				</button>
				<button
					type="button"
					class="flex-1 rounded-md py-1.5 transition {mode === 'register'
						? 'bg-white font-medium shadow-sm'
						: 'text-neutral-500'}"
					onclick={() => (mode = 'register')}
				>
					{$t('auth.register')}
				</button>
			</div>

			{#if desktop}
				<label class="block text-sm">
					<span class="mb-1 block text-neutral-600">{$t('auth.server_url')}</span>
					<input
						type="url"
						bind:value={serverUrl}
						required
						placeholder="https://integrateur.mon-entreprise.fr"
						class="w-full rounded-lg border border-neutral-300 px-3 py-2 font-mono text-xs focus:border-neutral-900 focus:outline-none"
					/>
				</label>
			{/if}

			{#if mode === 'register'}
				<label class="block text-sm">
					<span class="mb-1 block text-neutral-600">{$t('auth.display_name')}</span>
					<input
						type="text"
						bind:value={displayName}
						class="w-full rounded-lg border border-neutral-300 px-3 py-2 focus:border-neutral-900 focus:outline-none"
					/>
				</label>
			{/if}

			<label class="block text-sm">
				<span class="mb-1 block text-neutral-600">{$t('auth.email')}</span>
				<input
					type="email"
					bind:value={email}
					required
					class="w-full rounded-lg border border-neutral-300 px-3 py-2 focus:border-neutral-900 focus:outline-none"
				/>
			</label>

			<label class="block text-sm">
				<span class="mb-1 block text-neutral-600">{$t('auth.password')}</span>
				<input
					type="password"
					bind:value={password}
					required
					minlength={mode === 'register' ? 10 : undefined}
					class="w-full rounded-lg border border-neutral-300 px-3 py-2 focus:border-neutral-900 focus:outline-none"
				/>
				{#if mode === 'register'}
					<!-- Jauge de complexité (retour test) -->
					{#if password}
						<div class="mt-2 flex items-center gap-2" data-testid="password-gauge">
							<div class="flex h-1.5 flex-1 gap-1">
								{#each [0, 1, 2, 3] as segment (segment)}
									<div
										class="flex-1 rounded-full transition-colors"
										style="background:{segment < strength
											? strengthColors[strength]
											: 'var(--color-neutral-200)'}"
									></div>
								{/each}
							</div>
							<span class="shrink-0 text-xs" style="color:{strengthColors[strength]}">
								{$t(`auth.strength_${strengthLabels[strength]}`)}
							</span>
						</div>
					{/if}
					<span class="mt-1 block text-xs text-neutral-400">{$t('auth.password_hint')}</span>
				{/if}
			</label>

			{#if mode === 'register'}
				<label class="block text-sm">
					<span class="mb-1 block text-neutral-600">{$t('auth.password_confirm')}</span>
					<input
						type="password"
						bind:value={passwordConfirm}
						required
						class="w-full rounded-lg border px-3 py-2 focus:outline-none {confirmMismatch
							? 'border-red-400 focus:border-red-500'
							: 'border-neutral-300 focus:border-neutral-900'}"
					/>
					{#if confirmMismatch}
						<span class="mt-1 block text-xs text-red-600">{$t('auth.password_mismatch')}</span>
					{/if}
				</label>
			{/if}

			{#if error}
				<p class="rounded-lg bg-red-50 px-3 py-2 text-sm text-red-700">{error}</p>
			{/if}

			<button
				type="submit"
				disabled={busy}
				class="w-full rounded-lg bg-indigo-600 py-2 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-50"
			>
				{busy ? '…' : mode === 'login' ? $t('auth.login') : $t('auth.register')}
			</button>

			{#if mode === 'login'}
				<a
					href="/forgot-password"
					class="block text-center text-xs text-neutral-500 hover:text-neutral-800"
				>
					{$t('auth.forgot_link')}
				</a>
			{/if}

			<p class="text-center text-xs text-neutral-400">{$t('auth.oauth_soon')}</p>
		</form>
	</div>
</main>
