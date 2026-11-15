<script lang="ts">
	import { tick } from 'svelte';

	type Props = {
		open: boolean;
		sheets: string[];
		selected?: string[];
		busy?: boolean;
		error?: string | null;
		onconfirm: (selected: string[]) => void;
		oncancel: () => void;
	};

	let {
		open,
		sheets,
		selected = [],
		busy = false,
		error = null,
		onconfirm,
		oncancel
	}: Props = $props();

	let checked = $state<Record<string, boolean>>({});
	let confirmBtn: HTMLButtonElement | undefined = $state();

	$effect(() => {
		if (!open) return;
		const next: Record<string, boolean> = {};
		const pref = new Set(selected.map((s) => s.trim()).filter(Boolean));
		for (const name of sheets) {
			next[name] = pref.size === 0 ? true : pref.has(name);
		}
		checked = next;
	});

	const picked = $derived(sheets.filter((s) => checked[s]));

	$effect(() => {
		if (!open) return;
		const previousFocus =
			document.activeElement instanceof HTMLElement ? document.activeElement : null;

		function onKeydown(e: KeyboardEvent) {
			if (e.key === 'Escape') {
				e.preventDefault();
				oncancel();
			}
		}
		window.addEventListener('keydown', onKeydown);
		let cancelled = false;
		void tick().then(() => {
			if (!cancelled) confirmBtn?.focus();
		});
		return () => {
			cancelled = true;
			window.removeEventListener('keydown', onKeydown);
			if (previousFocus?.isConnected) previousFocus.focus();
		};
	});

	function toggle(name: string) {
		checked = { ...checked, [name]: !checked[name] };
	}

	function selectAll() {
		const next: Record<string, boolean> = {};
		for (const name of sheets) next[name] = true;
		checked = next;
	}

	function selectNone() {
		const next: Record<string, boolean> = {};
		for (const name of sheets) next[name] = false;
		checked = next;
	}
</script>

{#if open}
	<div class="backdrop" role="presentation" onclick={oncancel}>
		<div
			class="dialog"
			role="dialog"
			aria-modal="true"
			aria-labelledby="sheet-picker-title"
			tabindex="-1"
			onclick={(e) => e.stopPropagation()}
		>
			<h2 id="sheet-picker-title">Feuilles</h2>
			{#if busy}
				<p class="hint">Lecture…</p>
			{:else if error}
				<p class="err">{error}</p>
			{:else if sheets.length === 0}
				<p class="hint">Aucune feuille</p>
			{:else}
				<div class="toolbar">
					<button type="button" class="linkish" onclick={selectAll}>Tout</button>
					<button type="button" class="linkish" onclick={selectNone}>Rien</button>
				</div>
				<ul class="list">
					{#each sheets as name (name)}
						<li>
							<label>
								<input
									type="checkbox"
									checked={checked[name] ?? false}
									onchange={() => toggle(name)}
								/>
								<span>{name}</span>
							</label>
						</li>
					{/each}
				</ul>
			{/if}
			<div class="actions">
				<button type="button" class="ghost" onclick={oncancel}>Annuler</button>
				<button
					type="button"
					class="primary"
					bind:this={confirmBtn}
					disabled={busy || picked.length === 0}
					onclick={() => onconfirm(picked)}
				>
					Utiliser
				</button>
			</div>
		</div>
	</div>
{/if}

<style>
	.backdrop {
		position: fixed;
		inset: 0;
		background: rgba(20, 32, 28, 0.45);
		display: grid;
		place-items: center;
		padding: 1rem;
		z-index: 80;
	}

	.dialog {
		width: min(100%, 22rem);
		background: #fffdf8;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		padding: 1.25rem 1.15rem 1.1rem;
		box-shadow: var(--shadow);
	}

	.dialog h2 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.15rem;
		letter-spacing: -0.03em;
	}

	.hint,
	.err {
		margin: 0.55rem 0 0.85rem;
		line-height: 1.4;
		font-size: 0.9rem;
	}

	.hint {
		color: var(--ink-muted);
	}

	.err {
		color: var(--danger);
	}

	.toolbar {
		display: flex;
		gap: 0.65rem;
		margin: 0.65rem 0 0.35rem;
	}

	.linkish {
		border: 0;
		background: transparent;
		padding: 0;
		color: var(--ink-muted);
		cursor: pointer;
		font-size: 0.82rem;
		text-decoration: underline;
		text-underline-offset: 2px;
	}

	.list {
		list-style: none;
		margin: 0 0 1rem;
		padding: 0;
		max-height: min(40vh, 16rem);
		overflow: auto;
		border: 1px solid var(--line);
		border-radius: calc(var(--radius) - 2px);
	}

	.list li {
		border-bottom: 1px solid var(--line);
	}

	.list li:last-child {
		border-bottom: 0;
	}

	.list label {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		padding: 0.45rem 0.65rem;
		cursor: pointer;
		font-size: 0.9rem;
	}

	.actions {
		display: flex;
		justify-content: flex-end;
		gap: 0.5rem;
	}

	.actions button {
		border: 1px solid var(--line);
		background: var(--surface);
		border-radius: 999px;
		padding: 0.5rem 0.9rem;
		cursor: pointer;
	}

	.ghost {
		background: transparent !important;
	}

	.primary {
		border: 0 !important;
		background: var(--accent, #0f6e56) !important;
		color: #f4fff9 !important;
		font-weight: 600;
	}

	.primary:disabled {
		opacity: 0.45;
		cursor: not-allowed;
	}
</style>
