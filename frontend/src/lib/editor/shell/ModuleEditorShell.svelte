<script lang="ts">
	import { onMount, type Snippet } from 'svelte';
	import type { ModuleKind } from '../catalog';
	import ModuleEditBand from './ModuleEditBand.svelte';
	import ModulePreviewBand from './ModulePreviewBand.svelte';
	import type { PreviewTable } from './preview';
	import {
		clampEditHeight,
		clampPreviewHeight,
		DEFAULT_EDIT_H,
		DEFAULT_PREVIEW_H,
		loadModuleEditorPrefs,
		saveModuleEditorPrefs
	} from './prefs';

	let {
		flowId = '',
		moduleKind = null as ModuleKind | null,
		moduleLabel = '',
		name = $bindable(''),
		editorMode = $bindable<'docked' | 'expanded'>('docked'),
		testBusy = false,
		testPreview = null as string | null,
		testTable = null as PreviewTable | null,
		testError = null as string | null,
		previewLimit = $bindable(10 as 10 | 100 | 1000),
		previewMode = $bindable<'brut' | 'tableau'>('tableau'),
		onPersist,
		onTest,
		onClear,
		onDuplicate,
		onDelete,
		onPreviewLimitChange,
		children
	}: {
		flowId?: string;
		moduleKind?: ModuleKind | null;
		moduleLabel?: string;
		name?: string;
		editorMode?: 'docked' | 'expanded';
		testBusy?: boolean;
		testPreview?: string | null;
		testTable?: PreviewTable | null;
		testError?: string | null;
		previewLimit?: 10 | 100 | 1000;
		previewMode?: 'brut' | 'tableau';
		onPersist: () => void;
		onTest: () => void;
		onClear: () => void;
		onDuplicate: () => void;
		onDelete: () => void;
		onPreviewLimitChange?: (limit: 10 | 100 | 1000) => void;
		children: Snippet;
	} = $props();
	let editBandCollapsed = $state(false);
	let previewBandCollapsed = $state(true);
	let editBandHeight = $state(DEFAULT_EDIT_H);
	let previewBandHeight = $state(DEFAULT_PREVIEW_H);
	let expandedRect = $state({ x: 32, y: 32, w: 960, h: 720 });

	let shellHost: HTMLElement | null = $state(null);
	let resizeKind: 'edit' | 'preview' | 'exp-h' | 'exp-w' | 'exp-move' | null = null;
	let resizeStartY = 0;
	let resizeStartX = 0;
	let resizeStartH = 0;
	let resizeStartW = 0;
	let resizeStartRect = { x: 0, y: 0, w: 0, h: 0 };

	onMount(() => {
		if (!flowId) return;
		const p = loadModuleEditorPrefs(flowId);
		editBandHeight = p.editBandHeight;
		previewBandHeight = p.previewBandHeight;
		editBandCollapsed = p.editBandCollapsed;
		previewBandCollapsed = p.previewBandCollapsed;
		if (p.expandedRect) expandedRect = p.expandedRect;
	});

	function persistPrefs() {
		if (!flowId) return;
		saveModuleEditorPrefs(flowId, {
			editBandHeight,
			previewBandHeight,
			editBandCollapsed,
			previewBandCollapsed,
			expandedRect
		});
	}

	function stageHeight(): number {
		const parent = shellHost?.parentElement;
		return parent?.clientHeight ?? 720;
	}

	function startEditResize(e: PointerEvent) {
		resizeKind = 'edit';
		resizeStartY = e.clientY;
		resizeStartH = editBandHeight;
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}

	function startPreviewResize(e: PointerEvent) {
		resizeKind = 'preview';
		resizeStartY = e.clientY;
		resizeStartH = previewBandHeight;
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}

	function onPointerMove(e: PointerEvent) {
		if (!resizeKind) return;
		const stageH = stageHeight();
		if (resizeKind === 'edit') {
			const dy = resizeStartY - e.clientY;
			editBandHeight = clampEditHeight(resizeStartH + dy, stageH);
		} else if (resizeKind === 'preview') {
			const dy = resizeStartY - e.clientY;
			previewBandHeight = clampPreviewHeight(resizeStartH + dy, stageH);
		} else if (resizeKind === 'exp-h') {
			const dy = e.clientY - resizeStartY;
			expandedRect = {
				...expandedRect,
				h: Math.max(280, resizeStartRect.h + dy)
			};
		} else if (resizeKind === 'exp-w') {
			const dx = e.clientX - resizeStartX;
			const dy = e.clientY - resizeStartY;
			expandedRect = {
				...expandedRect,
				w: Math.max(360, resizeStartRect.w + dx),
				h: Math.max(280, resizeStartRect.h + dy)
			};
		} else if (resizeKind === 'exp-move') {
			expandedRect = {
				...expandedRect,
				x: resizeStartRect.x + (e.clientX - resizeStartX),
				y: resizeStartRect.y + (e.clientY - resizeStartY)
			};
		}
	}

	function onPointerUp() {
		if (!resizeKind) return;
		resizeKind = null;
		persistPrefs();
	}

	function openPreviewBand() {
		if (!previewBandCollapsed) return;
		previewBandCollapsed = false;
		persistPrefs();
	}

	function handleTest() {
		openPreviewBand();
		onTest();
	}

	$effect(() => {
		if (testBusy) openPreviewBand();
	});

	function toggleExpand() {
		if (editorMode === 'docked') {
			const parent = shellHost?.parentElement;
			const w = Math.max(640, Math.floor((parent?.clientWidth ?? 900) * 0.92));
			const h = Math.max(480, Math.floor((parent?.clientHeight ?? 700) * 0.88));
			const x = Math.max(16, Math.floor(((parent?.clientWidth ?? 900) - w) / 2));
			const y = Math.max(16, Math.floor(((parent?.clientHeight ?? 700) - h) / 2));
			expandedRect = { x, y, w, h };
			editorMode = 'expanded';
			editBandCollapsed = false;
		} else {
			editorMode = 'docked';
		}
		persistPrefs();
	}

	function startExpMove(e: PointerEvent) {
		if ((e.target as HTMLElement).closest('button, input')) return;
		resizeKind = 'exp-move';
		resizeStartX = e.clientX;
		resizeStartY = e.clientY;
		resizeStartRect = { ...expandedRect };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}

	function startExpResize(e: PointerEvent) {
		resizeKind = 'exp-w';
		resizeStartX = e.clientX;
		resizeStartY = e.clientY;
		resizeStartRect = { ...expandedRect };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}

	$effect(() => {
		void editBandCollapsed;
		void previewBandCollapsed;
		void editBandHeight;
		void previewBandHeight;
		if (!flowId) return;
		// Évite de re-tracker les lectures internes de persistPrefs dans une boucle d’effets.
		queueMicrotask(() => persistPrefs());
	});
</script>

<svelte:window onpointermove={onPointerMove} onpointerup={onPointerUp} />

<div class="shell-host" bind:this={shellHost} class:expanded-mode={editorMode === 'expanded'}>
	{#if editorMode === 'docked'}
		<div class="dock">
			<ModuleEditBand
				bind:collapsed={editBandCollapsed}
				bind:height={editBandHeight}
				bind:name
				{moduleKind}
				{moduleLabel}
				expanded={false}
				{testBusy}
				{onPersist}
				onTest={handleTest}
				onToggleExpand={toggleExpand}
				{onClear}
				{onDuplicate}
				{onDelete}
				onResizeStart={startEditResize}
			>
				{@render children()}
			</ModuleEditBand>
			<ModulePreviewBand
				bind:collapsed={previewBandCollapsed}
				bind:height={previewBandHeight}
				bind:previewLimit
				bind:previewMode
				{testBusy}
				{testPreview}
				{testTable}
				{testError}
				onLimitChange={onPreviewLimitChange}
				onResizeStart={startPreviewResize}
			/>
		</div>
	{:else}
		<div class="expanded-backdrop" role="presentation" onclick={toggleExpand}></div>
		<div
			class="expanded-panel"
			role="dialog"
			aria-label="Édition module"
			style:left="{expandedRect.x}px"
			style:top="{expandedRect.y}px"
			style:width="{expandedRect.w}px"
			style:height="{expandedRect.h}px"
			onpointerdown={startExpMove}
		>
			<div class="expanded-inner">
				<ModuleEditBand
					bind:collapsed={editBandCollapsed}
					height={Math.max(200, expandedRect.h - (previewBandCollapsed ? 40 : previewBandHeight + 40))}
					bind:name
					{moduleKind}
					{moduleLabel}
					expanded={true}
					{testBusy}
					{onPersist}
					onTest={handleTest}
					onToggleExpand={toggleExpand}
					{onClear}
					{onDuplicate}
					{onDelete}
				>
					{@render children()}
				</ModuleEditBand>
				<ModulePreviewBand
					bind:collapsed={previewBandCollapsed}
					bind:height={previewBandHeight}
					bind:previewLimit
					bind:previewMode
					{testBusy}
					{testPreview}
					{testTable}
					{testError}
					onLimitChange={onPreviewLimitChange}
				/>
			</div>
			<button
				type="button"
				class="exp-resize"
				aria-label="Redimensionner"
				onpointerdown={startExpResize}
			></button>
		</div>
	{/if}
</div>

<style>
	.shell-host {
		flex: 0 0 auto;
		display: flex;
		flex-direction: column;
		min-height: 0;
		z-index: 5;
	}
	.shell-host.expanded-mode {
		position: absolute;
		inset: 0;
		pointer-events: none;
		z-index: 40;
	}
	.shell-host.expanded-mode .expanded-backdrop,
	.shell-host.expanded-mode .expanded-panel {
		pointer-events: auto;
	}
	.dock {
		display: flex;
		flex-direction: column;
		min-height: 0;
		box-shadow: 0 -6px 18px color-mix(in srgb, #1a2e22 8%, transparent);
	}
	.expanded-backdrop {
		position: absolute;
		inset: 0;
		background: color-mix(in srgb, #1a2e22 28%, transparent);
		z-index: 40;
	}
	.expanded-panel {
		position: absolute;
		z-index: 41;
		display: flex;
		flex-direction: column;
		border: 1px solid var(--line);
		border-radius: 14px;
		background: color-mix(in srgb, #fffdf8 98%, transparent);
		box-shadow: var(--shadow);
		overflow: hidden;
		min-width: 360px;
		min-height: 280px;
	}
	.expanded-inner {
		flex: 1 1 auto;
		min-height: 0;
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}
	.expanded-inner :global(.edit-band),
	.expanded-inner :global(.preview-band) {
		border-top: 0;
	}
	.expanded-inner :global(.edit-band .band-body) {
		flex: 1 1 auto;
		height: auto !important;
	}
	.exp-resize {
		position: absolute;
		right: 0;
		bottom: 0;
		width: 1rem;
		height: 1rem;
		border: 0;
		padding: 0;
		cursor: nwse-resize;
		background: linear-gradient(
			135deg,
			transparent 55%,
			color-mix(in srgb, var(--ink-muted) 55%, transparent) 55%
		);
	}
</style>
