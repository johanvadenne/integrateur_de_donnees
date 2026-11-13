<script lang="ts">
	import { tick } from 'svelte';

	type Props = {
		open: boolean;
		title: string;
		message: string;
		confirmLabel?: string;
		cancelLabel?: string;
		danger?: boolean;
		onconfirm: () => void;
		oncancel: () => void;
	};

	let {
		open,
		title,
		message,
		confirmLabel = 'Confirmer',
		cancelLabel = 'Annuler',
		danger = false,
		onconfirm,
		oncancel
	}: Props = $props();

	let cancelBtn: HTMLButtonElement | undefined = $state();
	let confirmBtn: HTMLButtonElement | undefined = $state();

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
			if (cancelled) return;
			const target = danger ? cancelBtn : confirmBtn;
			target?.focus();
		});

		return () => {
			cancelled = true;
			window.removeEventListener('keydown', onKeydown);
			if (previousFocus?.isConnected) {
				previousFocus.focus();
			}
		};
	});
</script>

{#if open}
	<div class="backdrop" role="presentation" onclick={oncancel}>
		<div
			class="dialog"
			role="alertdialog"
			aria-modal="true"
			aria-labelledby="confirm-title"
			tabindex="-1"
			onclick={(e) => e.stopPropagation()}
		>
			<h2 id="confirm-title">{title}</h2>
			<p>{message}</p>
			<div class="actions">
				<button type="button" class="ghost" bind:this={cancelBtn} onclick={oncancel}>{cancelLabel}</button>
				<button type="button" class:danger bind:this={confirmBtn} onclick={onconfirm}>{confirmLabel}</button>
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
		width: min(100%, 24rem);
		background: #fffdf8;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		padding: 1.35rem 1.25rem 1.2rem;
		box-shadow: var(--shadow);
	}

	.dialog h2 {
		margin: 0;
		font-family: var(--font-display);
		font-size: 1.2rem;
		letter-spacing: -0.03em;
	}

	.dialog p {
		margin: 0.55rem 0 1.15rem;
		color: var(--ink-muted);
		line-height: 1.45;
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

	.actions button.danger {
		border: 0 !important;
		background: var(--danger) !important;
		color: #fff8f7 !important;
		font-weight: 600;
	}
</style>
