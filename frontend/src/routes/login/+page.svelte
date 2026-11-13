<script lang="ts">
	import { goto } from '$app/navigation';

	import { login, register, user } from '#lib/stores/auth.js';

	let mode = $state<'login' | 'register'>('login');
	let email = $state('');
	let password = $state('');
	let passwordConfirm = $state('');
	let displayName = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);

	/** Jauge 0–4 (FT-01 / retours v2). */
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
	const strengthLabels = ['Trop faible', 'Faible', 'Correct', 'Bon', 'Fort'];
	const strengthColors = ['#9b2c2c', '#c05621', '#b7791f', '#2f855a', '#0f6e56'];
	const confirmMismatch = $derived(
		mode === 'register' && passwordConfirm.length > 0 && password !== passwordConfirm
	);

	$effect(() => {
		if ($user) goto('/onboarding');
	});

	function switchMode(next: 'login' | 'register') {
		mode = next;
		error = null;
		passwordConfirm = '';
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		error = null;

		if (mode === 'register') {
			if (password !== passwordConfirm) {
				error = 'Les mots de passe ne correspondent pas.';
				return;
			}
			if (strength < 2) {
				error = 'Mot de passe trop faible (10 caractères minimum, mélange conseillé).';
				return;
			}
		}

		busy = true;
		const failure =
			mode === 'login'
				? await login(email.trim(), password)
				: await register(email.trim(), password, displayName);
		busy = false;

		if (failure) {
			error = failure;
			return;
		}
		goto('/onboarding');
	}
</script>

<main class="shell">
	<section class="panel" aria-labelledby="auth-title">
		<p class="brand">BorderFlow</p>
		<h1 id="auth-title">{mode === 'login' ? 'Connexion' : 'Créer un compte'}</h1>
		<p class="lead">
			{mode === 'login'
				? 'Accédez à votre espace d’intégration de données.'
				: 'Inscrivez-vous pour commencer à orchestrer vos flux.'}
		</p>

		<div class="tabs" role="group" aria-label="Mode d’authentification">
			<button
				type="button"
				class:active={mode === 'login'}
				aria-pressed={mode === 'login'}
				onclick={() => switchMode('login')}
			>
				Connexion
			</button>
			<button
				type="button"
				class:active={mode === 'register'}
				aria-pressed={mode === 'register'}
				onclick={() => switchMode('register')}
			>
				Inscription
			</button>
		</div>

		<form onsubmit={submit}>
			{#if mode === 'register'}
				<label>
					<span>Nom affiché</span>
					<input
						type="text"
						name="display_name"
						autocomplete="name"
						bind:value={displayName}
						placeholder="Alex Dupont"
					/>
				</label>
			{/if}

			<label>
				<span>Email</span>
				<input
					type="email"
					name="email"
					autocomplete="username"
					required
					bind:value={email}
					placeholder="vous@entreprise.fr"
				/>
			</label>

			<label>
				<span>Mot de passe</span>
				<input
					type="password"
					name="password"
					autocomplete={mode === 'login' ? 'current-password' : 'new-password'}
					required
					minlength={mode === 'register' ? 10 : undefined}
					bind:value={password}
					placeholder="••••••••••"
				/>
			</label>

			{#if mode === 'register'}
				<div class="strength" aria-live="polite">
					<div class="strength-bar" aria-hidden="true">
						{#each [0, 1, 2, 3] as i}
							<span
								class="seg"
								style:background={i < strength ? strengthColors[strength] : 'var(--paper-deep)'}
							></span>
						{/each}
					</div>
					<p class="strength-label" style:color={strengthColors[strength]}>
						{password ? strengthLabels[strength] : 'Choisissez un mot de passe'}
					</p>
				</div>

				<label>
					<span>Confirmer le mot de passe</span>
					<input
						type="password"
						name="password_confirm"
						autocomplete="new-password"
						required
						bind:value={passwordConfirm}
						placeholder="••••••••••"
						aria-invalid={confirmMismatch}
					/>
				</label>
				{#if confirmMismatch}
					<p class="error" role="alert">Les mots de passe ne correspondent pas.</p>
				{/if}
			{/if}

			{#if error}
				<p class="error" role="alert">{error}</p>
			{/if}

			<button type="submit" disabled={busy || confirmMismatch}>
				{#if busy}
					{mode === 'login' ? 'Connexion…' : 'Création…'}
				{:else}
					{mode === 'login' ? 'Se connecter' : 'Créer mon compte'}
				{/if}
			</button>
		</form>

		{#if mode === 'login'}
			<p class="hint">
				Compte de démo : <code>demo@borderflow.local</code> /
				<code>BorderFlow1!</code>
			</p>
		{/if}
	</section>
</main>

<style>
	.shell {
		min-height: 100vh;
		display: grid;
		place-items: center;
		padding: 1.5rem;
	}

	.panel {
		width: min(100%, 26rem);
		padding: 2rem 1.75rem 1.75rem;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--surface);
		box-shadow: var(--shadow);
		backdrop-filter: blur(10px);
	}

	.brand {
		margin: 0 0 1.25rem;
		font-family: var(--font-display);
		font-weight: 800;
		font-size: clamp(2rem, 5vw, 2.4rem);
		letter-spacing: -0.045em;
		line-height: 1;
	}

	h1 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.35rem;
		font-weight: 700;
		letter-spacing: -0.03em;
	}

	.lead {
		margin: 0.4rem 0 1.25rem;
		color: var(--ink-muted);
		line-height: 1.45;
	}

	.tabs {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.35rem;
		padding: 0.3rem;
		margin-bottom: 1.25rem;
		border-radius: 12px;
		background: var(--paper-deep);
	}

	.tabs button {
		border: 0;
		border-radius: 9px;
		padding: 0.55rem 0.75rem;
		background: transparent;
		color: var(--ink-muted);
		font-weight: 500;
		cursor: pointer;
	}

	.tabs button.active {
		background: #fffdf8;
		color: var(--ink);
		box-shadow: 0 1px 3px rgba(20, 32, 28, 0.1);
	}

	form {
		display: grid;
		gap: 1rem;
	}

	label {
		display: grid;
		gap: 0.4rem;
	}

	label span {
		font-size: 0.92rem;
		font-weight: 500;
	}

	input {
		width: 100%;
		border: 1px solid var(--line);
		border-radius: 10px;
		padding: 0.75rem 0.85rem;
		background: #fffdf8;
		color: var(--ink);
	}

	input:focus {
		outline: 2px solid color-mix(in srgb, var(--accent) 45%, transparent);
		outline-offset: 1px;
		border-color: var(--accent);
	}

	input[aria-invalid='true'] {
		border-color: var(--danger);
	}

	.strength {
		display: grid;
		gap: 0.35rem;
		margin-top: -0.35rem;
	}

	.strength-bar {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: 0.3rem;
	}

	.seg {
		height: 0.35rem;
		border-radius: 999px;
	}

	.strength-label {
		margin: 0;
		font-size: 0.82rem;
	}

	button[type='submit'] {
		margin-top: 0.25rem;
		border: 0;
		border-radius: 10px;
		padding: 0.85rem 1rem;
		background: var(--accent);
		color: #f7fff9;
		font-weight: 600;
		cursor: pointer;
	}

	button[type='submit']:hover:not(:disabled) {
		background: var(--accent-hover);
	}

	button[type='submit']:disabled {
		opacity: 1;
		cursor: not-allowed;
		background: color-mix(in srgb, var(--accent) 45%, var(--paper-deep));
		color: color-mix(in srgb, #f7fff9 70%, var(--ink-muted));
	}

	.error {
		margin: 0;
		color: var(--danger);
		font-size: 0.92rem;
	}

	.hint {
		margin: 1.25rem 0 0;
		font-size: 0.82rem;
		color: var(--ink-muted);
		line-height: 1.45;
	}

	code {
		font-size: 0.8rem;
		background: var(--paper-deep);
		padding: 0.1rem 0.35rem;
		border-radius: 4px;
	}
</style>
