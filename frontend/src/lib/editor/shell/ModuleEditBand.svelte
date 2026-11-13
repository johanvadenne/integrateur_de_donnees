<script lang="ts">
	import type { Snippet } from 'svelte';
	import ModuleIcon from '../ModuleIcon.svelte';
	import type { ModuleKind } from '../catalog';

	let {
		collapsed = $bindable(false),
		height = $bindable(280),
		moduleKind = null as ModuleKind | null,
		moduleLabel = '',
		name = $bindable(''),
		expanded = false,
		testBusy = false,
		onPersist,
		onTest,
		onToggleExpand,
		onClear,
		onDuplicate,
		onDelete,
		onResizeStart,
		children
	}: {
		collapsed?: boolean;
		height?: number;
		moduleKind?: ModuleKind | null;
		moduleLabel?: string;
		name?: string;
		expanded?: boolean;
		testBusy?: boolean;
		onPersist: () => void;
		onTest: () => void;
		onToggleExpand: () => void;
		onClear: () => void;
		onDuplicate: () => void;
		onDelete: () => void;
		onResizeStart?: (e: PointerEvent) => void;
		children: Snippet;
	} = $props();
</script>

<section class="edit-band" class:collapsed aria-label="Édition module">
	<button
		type="button"
		class="band-resize"
		aria-label="Redimensionner l’édition"
		onpointerdown={(e) => onResizeStart?.(e)}
	></button>
	<header class="band-head">
		{#if moduleKind}
			<span class="kind-ico" aria-hidden="true">
				<ModuleIcon type={moduleKind} />
			</span>
			<span class="kind-label">{moduleLabel}</span>
			<input
				class="name"
				type="text"
				bind:value={name}
				onblur={onPersist}
				onkeydown={(e) => {
					if (e.key === 'Enter') {
						e.preventDefault();
						onPersist();
					}
				}}
				aria-label="Nom"
			/>
		{:else}
			<span class="empty">Aucun module</span>
		{/if}
		<div class="actions">
			{#if moduleKind}
				<button
					type="button"
					class="primary-sm"
					disabled={testBusy}
					onclick={onTest}
					title="Tester (Ctrl+Entrée)"
				>
					{testBusy ? '…' : 'Tester'}
				</button>
				<button
					type="button"
					class="icon-tool"
					aria-label={expanded ? 'Réduire' : 'Agrandir'}
					title={expanded ? 'Réduire' : 'Agrandir'}
					onclick={onToggleExpand}
				>
					{#if expanded}
						<svg viewBox="0 0 24 24" aria-hidden="true"
							><path
								fill="currentColor"
								d="M7 14H5v5h5v-2H7zm12-9h-5v2h3v3h2zm-5 14v-2h3v-3h2v5zm-7-9H5V5h5v2H7z"
							/></svg
						>
					{:else}
						<svg viewBox="0 0 24 24" aria-hidden="true"
							><path
								fill="currentColor"
								d="M7 14H5v5h5v-2H7v-3zm0-4V7h3V5H5v5zm12 9h-3v2h5v-5h-2zm0-14h-5v2h3v3h2z"
							/></svg
						>
					{/if}
				</button>
				<button
					type="button"
					class="icon-tool"
					aria-label="Dupliquer"
					title="Dupliquer"
					onclick={onDuplicate}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"
						><path
							fill="currentColor"
							d="M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z"
						/></svg
					>
				</button>
				<button
					type="button"
					class="icon-tool danger"
					aria-label="Supprimer"
					title="Supprimer"
					onclick={onDelete}
				>
					<svg viewBox="0 0 24 24" aria-hidden="true"
						><path
							fill="currentColor"
							d="M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6v12zM19 4h-3.5l-1-1h-5l-1 1H5v2h14V4z"
						/></svg
					>
				</button>
			{/if}
			<button
				type="button"
				class="icon-tool"
				aria-label={collapsed ? 'Déplier' : 'Replier'}
				title={collapsed ? 'Déplier' : 'Replier'}
				onclick={() => (collapsed = !collapsed)}
			>
				{collapsed ? '▴' : '▾'}
			</button>
			{#if moduleKind}
				<button type="button" class="icon-x" aria-label="Fermer" onclick={onClear}>×</button>
			{/if}
		</div>
	</header>
	{#if !collapsed}
		<div class="band-body" style:height="{height}px">
			{#if moduleKind}
				{@render children()}
			{:else}
				<p class="empty-line">Sélectionnez un module</p>
			{/if}
		</div>
	{/if}
</section>

<style>
	.edit-band {
		position: relative;
		display: flex;
		flex-direction: column;
		border-top: 1px solid var(--line);
		background: color-mix(in srgb, #fffdf8 98%, transparent);
		min-height: 0;
	}
	.band-resize {
		position: absolute;
		top: -3px;
		left: 0;
		right: 0;
		height: 6px;
		border: 0;
		padding: 0;
		cursor: ns-resize;
		background: transparent;
		z-index: 2;
	}
	.band-head {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		padding: 0.4rem 0.65rem;
		border-bottom: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
		min-height: 2.4rem;
	}
	.kind-ico {
		display: grid;
		place-items: center;
		width: 1.5rem;
		height: 1.5rem;
		color: var(--ink);
		flex-shrink: 0;
	}
	.kind-label {
		font-size: 0.78rem;
		font-weight: 650;
		color: var(--ink-muted);
		flex-shrink: 0;
	}
	.name {
		flex: 1 1 auto;
		min-width: 0;
		border: 1px solid var(--line);
		border-radius: 8px;
		padding: 0.3rem 0.5rem;
		font: inherit;
		font-size: 0.85rem;
		background: #fff;
	}
	.empty {
		flex: 1;
		font-size: 0.85rem;
		color: var(--ink-muted);
	}
	.empty-line {
		margin: 0.5rem 0;
		font-size: 0.85rem;
		color: var(--ink-muted);
	}
	.actions {
		display: flex;
		align-items: center;
		gap: 0.2rem;
		margin-left: auto;
		flex-shrink: 0;
	}
	.primary-sm {
		border: 0;
		border-radius: 8px;
		padding: 0.35rem 0.65rem;
		font-size: 0.8rem;
		font-weight: 650;
		cursor: pointer;
		background: var(--accent, #0f6e56);
		color: #fff;
	}
	.primary-sm:disabled {
		opacity: 0.6;
		cursor: default;
	}
	.icon-tool {
		border: 0;
		background: transparent;
		cursor: pointer;
		width: 1.85rem;
		height: 1.85rem;
		display: grid;
		place-items: center;
		color: var(--ink-muted);
		border-radius: 8px;
	}
	.icon-tool:hover {
		background: color-mix(in srgb, var(--paper-deep) 40%, white);
		color: var(--ink);
	}
	.icon-tool.danger:hover {
		color: var(--danger, #b42318);
	}
	.icon-tool svg {
		width: 1.05rem;
		height: 1.05rem;
	}
	.icon-x {
		border: 0;
		background: transparent;
		cursor: pointer;
		font-size: 1.25rem;
		line-height: 1;
		width: 1.7rem;
		height: 1.7rem;
		color: var(--ink-muted);
	}
	.band-body {
		overflow: auto;
		padding: 0.45rem 0.65rem 0.35rem;
		min-height: 0;
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}
	.band-body :global(.panel-layout) {
		flex: 1 1 auto;
		min-height: 0;
	}
	.band-body :global(label),
	.band-body :global(input),
	.band-body :global(select),
	.band-body :global(textarea) {
		max-width: 34rem;
	}
	.band-body :global(.map-board),
	.band-body :global(.fields-list),
	.band-body :global(.code-editor),
	.band-body :global(.filter-layout) {
		max-width: none;
	}
</style>
