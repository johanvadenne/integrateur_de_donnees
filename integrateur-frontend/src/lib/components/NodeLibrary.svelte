<script lang="ts">
	/** Bibliothèque de nœuds (T-088) : catégories + ajout au canvas.
	 * Les services (PostgreSQL, Gmail…) sont regroupés sous l'unique nœud
	 * « Connexion » (retour test) — le service se choisit dans l'inspecteur. */
	import { CATEGORIES, LIBRARY_ENTRIES } from '$lib/editor/catalog';
	import { categoryIcon, icon as svgIcon } from '$lib/icons';

	let { onAdd }: { onAdd: (type: string) => void } = $props();

	let search = $state('');

	const visible = $derived(
		LIBRARY_ENTRIES.filter(
			(n) =>
				!search ||
				n.label.toLowerCase().includes(search.toLowerCase()) ||
				n.type.includes(search.toLowerCase())
		)
	);
	const categories = $derived(
		Object.entries(CATEGORIES).filter(([key]) => visible.some((n) => n.category === key))
	);
</script>

<div class="flex h-full w-56 flex-col border-r border-neutral-200 bg-white">
	<div class="border-b border-neutral-100 p-2">
		<input
			type="search"
			bind:value={search}
			placeholder="Rechercher…"
			class="w-full rounded-lg border border-neutral-200 px-2 py-1.5 text-sm focus:border-neutral-400 focus:outline-none"
		/>
	</div>
	<div class="flex-1 overflow-auto p-2">
		{#each categories as [key, category] (key)}
			<p class="mt-2 mb-1 px-1 text-xs font-semibold tracking-wide text-neutral-400 uppercase">
				{category.label}
			</p>
			{#each visible.filter((n) => n.category === key) as def (def.type)}
				<!-- Bandeau gauche = code couleur de la catégorie (comme les nœuds) -->
				<button
					class="mb-1 flex w-full cursor-grab items-center gap-2 rounded-lg border border-neutral-200 py-2 pr-2 pl-2.5 text-left text-sm transition hover:border-neutral-300 hover:bg-neutral-50 active:cursor-grabbing"
					style="border-left: 3px solid {category.color}"
					draggable="true"
					ondragstart={(event) => {
						event.dataTransfer?.setData('application/x-node-type', def.type);
						if (event.dataTransfer) event.dataTransfer.effectAllowed = 'copy';
					}}
					onclick={() => onAdd(def.type)}
					title={def.type}
				>
					<span
						class="library-icon w-4 shrink-0 text-center"
						style="color:{category.color}"
					>
						{@html svgIcon(def.icon) ?? categoryIcon(def.category) ?? ''}
					</span>
					{def.label}
				</button>
			{/each}
		{/each}
	</div>
</div>

<style>
	.library-icon :global(svg) {
		width: 16px;
		height: 16px;
		display: inline-block;
		vertical-align: -3px;
	}
</style>
