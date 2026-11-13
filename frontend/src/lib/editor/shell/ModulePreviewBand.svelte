<script lang="ts">
	import type { PreviewTable } from './preview';

	const LIMITS = [10, 100, 1000] as const;
	const MAX_CELLS = 50_000;

	let {
		collapsed = $bindable(false),
		height = $bindable(160),
		testBusy = false,
		testPreview = null as string | null,
		testTable = null as PreviewTable | null,
		testError = null as string | null,
		previewLimit = $bindable(10 as 10 | 100 | 1000),
		previewMode = $bindable<'brut' | 'tableau'>('tableau'),
		onLimitChange,
		onResizeStart
	}: {
		collapsed?: boolean;
		height?: number;
		testBusy?: boolean;
		testPreview?: string | null;
		testTable?: PreviewTable | null;
		testError?: string | null;
		previewLimit?: 10 | 100 | 1000;
		previewMode?: 'brut' | 'tableau';
		onLimitChange?: (limit: 10 | 100 | 1000) => void;
		onResizeStart?: (e: PointerEvent) => void;
	} = $props();

	const cellCount = $derived((testTable?.fields.length ?? 0) * (testTable?.rows.length ?? 0));
	const tableTooBig = $derived(cellCount > MAX_CELLS);
	const shownRows = $derived((testTable?.rows ?? []).slice(0, previewLimit));
</script>

<section class="preview-band" class:collapsed aria-label="Aperçu module">
	<button
		type="button"
		class="band-resize"
		aria-label="Redimensionner l’aperçu"
		onpointerdown={(e) => onResizeStart?.(e)}
	></button>
	<header class="band-head">
		<span class="band-title">Aperçu</span>
		<div class="head-tools">
			<div class="seg" role="group" aria-label="Mode aperçu">
				<button
					type="button"
					class:active={previewMode === 'brut'}
					onclick={() => (previewMode = 'brut')}>Brut</button
				>
				<button
					type="button"
					class:active={previewMode === 'tableau'}
					onclick={() => (previewMode = 'tableau')}>Tableau</button
				>
			</div>
			<select
				class="limit"
				aria-label="Lignes"
				value={String(previewLimit)}
				onchange={(e) => {
					const v = Number((e.currentTarget as HTMLSelectElement).value) as 10 | 100 | 1000;
					previewLimit = v;
					onLimitChange?.(v);
				}}
			>
				{#each LIMITS as n}
					<option value={String(n)}>{n}</option>
				{/each}
			</select>
			<button
				type="button"
				class="icon-tool"
				aria-label={collapsed ? 'Déplier' : 'Replier'}
				title={collapsed ? 'Déplier' : 'Replier'}
				onclick={() => (collapsed = !collapsed)}
			>
				{collapsed ? '▴' : '▾'}
			</button>
		</div>
	</header>
	{#if !collapsed}
		<div class="band-body" style:height="{height}px">
			{#if testBusy}
				<p class="meta">…</p>
			{:else if testError}
				<p class="err" role="alert">{testError}</p>
			{:else if previewMode === 'tableau'}
				{#if !testTable || testTable.fields.length === 0}
					{#if testPreview}
						<p class="meta">Passez en Brut.</p>
					{:else}
						<p class="meta">—</p>
					{/if}
				{:else if tableTooBig}
					<p class="err" role="alert">
						Volume trop élevé ({cellCount} cellules). Brut ou limite plus basse.
					</p>
					{#if testPreview}
						<pre class="preview truncated">{testPreview.slice(0, 4000)}{testPreview.length > 4000
							? '…'
							: ''}</pre
						>
					{/if}
				{:else}
					<div class="table-wrap">
						<table>
							<thead>
								<tr>
									{#each testTable.fields as col}
										<th>{col}</th>
									{/each}
								</tr>
							</thead>
							<tbody>
								{#each shownRows as row}
									<tr>
										{#each testTable.fields as _, i}
											<td>{row[i] ?? ''}</td>
										{/each}
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			{:else if testPreview}
				<pre class="preview">{testPreview}</pre>
			{:else}
				<p class="meta">—</p>
			{/if}
		</div>
	{/if}
</section>

<style>
	.preview-band {
		position: relative;
		display: flex;
		flex-direction: column;
		border-top: 1px solid var(--line);
		background: color-mix(in srgb, #fffdf8 96%, transparent);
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
		justify-content: space-between;
		gap: 0.5rem;
		padding: 0.28rem 0.65rem;
		border-bottom: 1px solid color-mix(in srgb, var(--line) 70%, transparent);
	}
	.band-title {
		font-size: 0.75rem;
		font-weight: 700;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: var(--ink-muted);
	}
	.head-tools {
		display: flex;
		align-items: center;
		gap: 0.35rem;
	}
	.seg {
		display: inline-flex;
		border: 1px solid var(--line);
		border-radius: 8px;
		overflow: hidden;
		background: #fff;
	}
	.seg button {
		border: 0;
		background: transparent;
		padding: 0.22rem 0.45rem;
		font-size: 0.72rem;
		font-weight: 650;
		cursor: pointer;
		color: var(--ink-muted);
	}
	.seg button.active {
		background: color-mix(in srgb, var(--accent) 12%, white);
		color: var(--ink);
	}
	.limit {
		border: 1px solid var(--line);
		border-radius: 8px;
		padding: 0.2rem 0.35rem;
		font: inherit;
		font-size: 0.72rem;
		background: #fff;
	}
	.icon-tool {
		border: 0;
		background: transparent;
		cursor: pointer;
		font-size: 0.85rem;
		line-height: 1;
		color: var(--ink-muted);
		padding: 0.15rem 0.35rem;
	}
	.band-body {
		overflow: auto;
		padding: 0.4rem 0.65rem 0.5rem;
		min-height: 0;
	}
	.meta {
		margin: 0;
		font-size: 0.82rem;
		color: var(--ink-muted);
	}
	.err {
		margin: 0 0 0.35rem;
		font-size: 0.82rem;
		color: var(--danger, #b42318);
	}
	.preview {
		margin: 0;
		font-size: 0.72rem;
		line-height: 1.4;
		white-space: pre-wrap;
		font-family: ui-monospace, 'Cascadia Code', 'SF Mono', Menlo, monospace;
	}
	.preview.truncated {
		opacity: 0.85;
	}
	.table-wrap {
		overflow: auto;
		max-width: 100%;
	}
	table {
		border-collapse: collapse;
		font-size: 0.72rem;
		width: max-content;
		min-width: 100%;
	}
	th,
	td {
		border: 1px solid color-mix(in srgb, var(--line) 80%, transparent);
		padding: 0.22rem 0.4rem;
		text-align: left;
		white-space: nowrap;
		max-width: 14rem;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	th {
		background: color-mix(in srgb, var(--paper-deep) 35%, white);
		font-weight: 650;
		position: sticky;
		top: 0;
	}
</style>
