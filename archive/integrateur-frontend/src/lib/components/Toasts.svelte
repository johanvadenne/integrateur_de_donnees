<script lang="ts">
	/** Affichage des toasts (T-110), monté dans le layout applicatif. */
	import { dismiss, toasts } from '$lib/stores/toast';

	const styles: Record<string, string> = {
		success: 'border-green-200 bg-green-50 text-green-800',
		error: 'border-red-200 bg-red-50 text-red-800',
		info: 'border-neutral-200 bg-white text-neutral-700',
		warning: 'border-amber-200 bg-amber-50 text-amber-800'
	};
</script>

<div class="pointer-events-none fixed right-4 bottom-4 z-50 flex w-72 flex-col gap-2">
	{#each $toasts as item (item.id)}
		<button
			class="pointer-events-auto rounded-xl border px-3 py-2 text-left text-sm shadow-sm {styles[
				item.kind
			]}"
			onclick={() => dismiss(item.id)}
		>
			{item.text}
		</button>
	{/each}
</div>
