<script lang="ts">
	/**
	 * Boîte de dialogue réutilisable (overlay, Échap / clic-fond pour fermer,
	 * focus auto du premier champ). Theme-aware via les utilitaires Tailwind.
	 */
	import type { Snippet } from 'svelte';

	import { t } from '$lib/i18n';

	let {
		open = $bindable(false),
		title,
		children
	}: {
		open?: boolean;
		title: string;
		children: Snippet;
	} = $props();

	function close() {
		open = false;
	}

	/** Focus du premier champ à l'ouverture. */
	function autofocus(node: HTMLElement) {
		const field = node.querySelector<HTMLElement>('input, textarea, select');
		queueMicrotask(() => field?.focus());
	}
</script>

<svelte:window
	onkeydown={(event) => {
		if (open && event.key === 'Escape') {
			event.preventDefault();
			close();
		}
	}}
/>

{#if open}
	<div
		class="fixed inset-0 z-50 flex items-start justify-center bg-black/30 pt-[15vh]"
		role="button"
		tabindex="-1"
		aria-label={$t('common.close')}
		onclick={close}
		onkeydown={(event) => event.key === 'Escape' && close()}
	>
		<!-- svelte-ignore a11y_click_events_have_key_events -->
		<!-- Le clic ne fait qu'empêcher la fermeture ; Échap est géré par la fenêtre. -->
		<div
			class="w-full max-w-md overflow-hidden rounded-xl border border-neutral-200 bg-white shadow-2xl"
			role="dialog"
			aria-modal="true"
			aria-label={title}
			tabindex="-1"
			onclick={(event) => event.stopPropagation()}
			use:autofocus
		>
			<div class="flex items-center justify-between border-b border-neutral-100 px-4 py-3">
				<h2 class="text-sm font-semibold">{title}</h2>
				<button
					class="px-1 text-neutral-400 transition hover:text-neutral-600"
					title={$t('common.close')}
					onclick={close}
				>
					✕
				</button>
			</div>
			<div class="p-4">
				{@render children()}
			</div>
		</div>
	</div>
{/if}
