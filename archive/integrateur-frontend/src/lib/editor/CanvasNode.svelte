<svelte:options runes={false} />

<script lang="ts">
	/**
	 * Nœud custom du canvas (refonte UX phase 2) : bandeau de catégorie,
	 * résumé de configuration et badge d'exécution.
	 *
	 * Monté par rete-svelte-plugin hors de l'arbre de l'app → mode legacy
	 * (`export let` + `$:`) : les props sont réassignées avec la même référence
	 * à chaque `area.update('node', id)`, ce que les runes ne recalculent pas.
	 */
	import type { ClassicPreset } from 'rete';

	import { t } from '$lib/i18n';

	import { categoryIcon, icon as svgIcon } from '$lib/icons';

	import { CATEGORIES, nodeDefOrFallback, summarizeConfig } from './catalog';
	import type { PipelineNode } from './rete';

	export let data: PipelineNode & { selected?: boolean };
	export let emit: (props: unknown) => void;

	$: def = nodeDefOrFallback(data.nodeType);
	$: category = CATEGORIES[def.category] ?? { label: '', color: '#64748b', icon: '▫' };
	// Logo SVG du type de nœud (retour test) — pour un connecteur, celui du service.
	$: iconSvg = svgIcon(def.icon) ?? categoryIcon(def.category);
	$: summary = summarizeConfig(data.nodeType, data.config ?? {});
	$: run = data.runState;

	function sortByIndex<K, I extends undefined | { index?: number }>(entries: [K, I][]) {
		return [...entries].sort((a, b) => ((a[1] && a[1].index) || 0) - ((b[1] && b[1].index) || 0));
	}
	$: inputs = sortByIndex(Object.entries(data.inputs));
	$: outputs = sortByIndex(Object.entries(data.outputs));

	/** Monte le socket du preset dans son emplacement (équivalent du Ref du plugin). */
	function socketRef(
		element: HTMLElement,
		params: { side: 'input' | 'output'; key: string; payload: ClassicPreset.Socket | undefined }
	) {
		emit({
			type: 'render',
			data: {
				type: 'socket',
				side: params.side,
				key: params.key,
				nodeId: data.id,
				element,
				payload: params.payload
			}
		});
		return {
			destroy: () => emit({ type: 'unmount', data: { element } })
		};
	}

	const generic = (key: string) => key === 'input' || key === 'output';
</script>

<div
	class="pnode"
	class:selected={data.selected}
	style:width="{data.width}px"
	style:--accent={data.accent}
	data-testid="node"
>
	<div class="accent"></div>
	{#if data.breakpoint}
		<span class="breakpoint" title="Point d'arrêt"></span>
	{/if}
	{#if data.issue}
		<!-- Configuration incomplète (validation éditeur) : visible avant d'exécuter -->
		<span
			class="issue"
			class:warn={data.issue === 'warning'}
			title={data.issue === 'error'
				? 'Configuration incomplète — voir l’onglet Problèmes'
				: 'Avertissement — voir l’onglet Problèmes'}
		>
			!
		</span>
	{/if}
	<div class="head">
		<span class="icon">{@html iconSvg ?? ''}</span>
		<span class="label" title={data.nodeType}>{data.label}</span>
	</div>
	{#if summary}
		<p class="summary" title={summary}>{summary}</p>
	{/if}
	<div class="ports">
		<div class="col">
			{#each inputs as [key, input] (key)}
				<div class="port in" data-testid={'input-' + key}>
					<span class="holder" use:socketRef={{ side: 'input', key, payload: input?.socket }}
					></span>
					{#if !generic(key)}<span class="pname">{key}</span>{/if}
				</div>
			{/each}
		</div>
		<div class="col">
			{#each outputs as [key, output] (key)}
				<div class="port out" data-testid={'output-' + key}>
					{#if !generic(key)}<span class="pname">{key}</span>{/if}
					<span class="holder" use:socketRef={{ side: 'output', key, payload: output?.socket }}
					></span>
				</div>
			{/each}
		</div>
	</div>
	{#if run}
		<p class="run {run.status}">
			{#if run.status === 'paused'}
				⏸ {$t('canvas.paused')}
			{:else if run.status === 'running'}
				<span class="spin">⟳</span>
				{$t('canvas.running')}
			{:else if run.status === 'success'}
				✓ {run.rows ?? '–'}
				{$t(run.rows === 1 ? 'canvas.row' : 'canvas.rows')}{#if run.ms != null}&nbsp;·
					{run.ms} ms{/if}
			{:else}
				✗ {run.error ?? $t('canvas.failed')}
			{/if}
		</p>
	{/if}
</div>

<style>
	.pnode {
		position: relative;
		box-sizing: border-box;
		background: var(--color-white);
		border: 1px solid var(--color-neutral-300);
		border-radius: 10px;
		box-shadow: 0 1px 3px rgb(0 0 0 / 6%);
		cursor: pointer;
		user-select: none;
		line-height: initial;
		font-family: ui-sans-serif, system-ui, sans-serif;
		transition:
			border-color 0.1s,
			box-shadow 0.1s;
	}
	.pnode:hover {
		border-color: var(--color-neutral-400);
	}
	.pnode.selected {
		border-color: var(--accent);
		box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 25%, transparent);
	}
	.accent {
		height: 4px;
		background: var(--accent);
		border-radius: 9px 9px 0 0;
	}
	.head {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 7px 10px 4px;
	}
	.icon {
		flex: none;
		width: 16px;
		display: inline-flex;
		align-items: center;
		justify-content: center;
		color: var(--accent);
	}
	.icon :global(svg) {
		width: 14px;
		height: 14px;
	}
	.label {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 14px;
		font-weight: 600;
		color: var(--color-neutral-900);
	}
	.summary {
		margin: 0;
		padding: 0 10px 5px 32px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-family: ui-monospace, 'Cascadia Code', monospace;
		font-size: 12px;
		color: var(--color-neutral-500);
	}
	.ports {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 8px;
		padding: 2px 0 8px;
	}
	.col {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
	}
	.port {
		display: flex;
		align-items: center;
		gap: 5px;
		height: 16px;
	}
	.port.in {
		margin-left: -8px;
	}
	.port.out {
		justify-content: flex-end;
		margin-right: -8px;
	}
	.pname {
		font-size: 9.5px;
		letter-spacing: 0.02em;
		text-transform: uppercase;
		color: var(--color-neutral-400);
	}
	.holder {
		display: inline-flex;
		flex: none;
	}
	.run {
		margin: 0;
		padding: 4px 10px 5px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		border-top: 1px solid var(--color-neutral-100);
		border-radius: 0 0 9px 9px;
		font-size: 10px;
	}
	.run.running {
		color: var(--color-blue-600);
		background: var(--color-blue-50);
	}
	.run.success {
		color: var(--color-green-700);
		background: var(--color-green-50);
	}
	.run.failed {
		color: var(--color-red-700);
		background: var(--color-red-50);
	}
	.run.paused {
		color: var(--color-amber-800);
		background: var(--color-amber-50);
	}
	.issue {
		position: absolute;
		top: 6px;
		right: 24px;
		display: flex;
		width: 15px;
		height: 15px;
		align-items: center;
		justify-content: center;
		border-radius: 50%;
		background: var(--color-red-600, #dc2626);
		box-shadow: 0 0 0 2px var(--color-white);
		color: #fff;
		font-size: 11px;
		font-weight: 700;
		line-height: 1;
	}
	.issue.warn {
		background: var(--color-amber-500, #f59e0b);
	}
	.breakpoint {
		position: absolute;
		top: 8px;
		right: 8px;
		width: 9px;
		height: 9px;
		border-radius: 50%;
		background: #ef4444;
		box-shadow: 0 0 0 2px var(--color-white);
	}
	.spin {
		display: inline-block;
		animation: rotate 1s linear infinite;
	}
	@keyframes rotate {
		to {
			transform: rotate(360deg);
		}
	}
</style>
