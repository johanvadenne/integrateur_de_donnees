<script lang="ts">
	import { configTabLabel, type ModuleKind } from '../catalog';
	import CodeEditor from '../CodeEditor.svelte';
	import {
		AGG_FNS,
		FIELD_TYPE_LABELS,
		JOIN_TYPES,
		type AggMetric,
		type FieldDef,
		type IncomingMode,
		type JoinType,
		type ProcessTab,
		type SortKey,
		type SwitchCase,
		type TransformVar
	} from './types';

	let {
		moduleType,
		tab = $bindable('entrants' as ProcessTab),
		incomingFields = [],
		joinLeftFields = [],
		joinRightFields = [],
		incomingMode = $bindable('all' as IncomingMode),
		incomingSelection = $bindable([] as string[]),
		filterExpression = $bindable(''),
		filterLanguage = $bindable('expression'),
		switchField = $bindable(''),
		switchCases = $bindable([] as SwitchCase[]),
		transformVars = $bindable([] as TransformVar[]),
		joinType = $bindable('inner' as JoinType),
		joinLeftKey = $bindable(''),
		joinRightKey = $bindable(''),
		joinPrefixRight = $bindable(false),
		joinRightPrefix = $bindable(''),
		scriptLanguage = $bindable('javascript'),
		scriptSource = $bindable(''),
		scriptMode = $bindable('batch' as 'row' | 'batch'),
		sortKeys = $bindable([] as SortKey[]),
		dedupeKeys = $bindable([] as string[]),
		dedupeKeep = $bindable('first' as 'first' | 'last'),
		aggGroupBy = $bindable([] as string[]),
		aggMetrics = $bindable([] as AggMetric[]),
		ifExpression = $bindable(''),
		aggSubTab = $bindable<'groupby' | 'metrics'>('groupby'),
		onPersist,
		onAppendFilter,
		onAddSwitchCase,
		onUpdateSwitchCase,
		onRemoveSwitchCase,
		onAddTransformVar,
		onUpdateTransformVar,
		onRemoveTransformVar,
		onInsertTransformExpr,
		onAddSortKey,
		onUpdateSortKey,
		onRemoveSortKey,
		onToggleDedupeKey,
		onAddAggMetric,
		onUpdateAggMetric,
		onRemoveAggMetric,
		onToggleGroupBy,
		onAppendIfExpr,
		onToggleIncomingField
	}: {
		moduleType: ModuleKind;
		tab?: ProcessTab;
		incomingFields?: FieldDef[];
		joinLeftFields?: FieldDef[];
		joinRightFields?: FieldDef[];
		incomingMode?: IncomingMode;
		incomingSelection?: string[];
		filterExpression?: string;
		filterLanguage?: string;
		switchField?: string;
		switchCases?: SwitchCase[];
		transformVars?: TransformVar[];
		joinType?: JoinType;
		joinLeftKey?: string;
		joinRightKey?: string;
		joinPrefixRight?: boolean;
		joinRightPrefix?: string;
		scriptLanguage?: string;
		scriptSource?: string;
		scriptMode?: 'row' | 'batch';
		sortKeys?: SortKey[];
		dedupeKeys?: string[];
		dedupeKeep?: 'first' | 'last';
		aggGroupBy?: string[];
		aggMetrics?: AggMetric[];
		ifExpression?: string;
		aggSubTab?: 'groupby' | 'metrics';
		onPersist: () => void;
		onAppendFilter: (token: string) => void;
		onAddSwitchCase: () => void;
		onUpdateSwitchCase: (index: number, value: string) => void;
		onRemoveSwitchCase: (index: number) => void;
		onAddTransformVar: () => void;
		onUpdateTransformVar: (index: number, patch: Partial<TransformVar>) => void;
		onRemoveTransformVar: (index: number) => void;
		onInsertTransformExpr: (index: number, token: string) => void;
		onAddSortKey: () => void;
		onUpdateSortKey: (index: number, patch: Partial<SortKey>) => void;
		onRemoveSortKey: (index: number) => void;
		onToggleDedupeKey: (field: string) => void;
		onAddAggMetric: () => void;
		onUpdateAggMetric: (index: number, patch: Partial<AggMetric>) => void;
		onRemoveAggMetric: (index: number) => void;
		onToggleGroupBy: (field: string) => void;
		onAppendIfExpr: (token: string) => void;
		onToggleIncomingField: (field: string) => void;
	} = $props();

	let filterEditor: { insertAtCursor: (token: string) => void } | null = $state(null);
	let scriptEditor: { insertAtCursor: (token: string) => void } | null = $state(null);

	function openTab(next: ProcessTab) {
		tab = next;
	}

	function fieldSelected(name: string): boolean {
		return incomingSelection.includes(name);
	}

	function insertFilterField(name: string) {
		if (filterEditor) {
			filterEditor.insertAtCursor(name);
		} else {
			onAppendFilter(name);
		}
		onPersist();
	}

	function onJoinPrefixToggle() {
		if (joinPrefixRight && !joinRightPrefix.trim()) {
			onPersist();
		} else {
			onPersist();
		}
	}
</script>

<div class="panel-layout">
	<nav class="panel-tabs-vert" role="tablist" aria-label="Propriétés">
		<button
			type="button"
			role="tab"
			aria-selected={tab === 'entrants'}
			class:active={tab === 'entrants'}
			onclick={() => openTab('entrants')}>Entrants</button
		>
		<button
			type="button"
			role="tab"
			aria-selected={tab === 'config'}
			class:active={tab === 'config'}
			onclick={() => openTab('config')}>{configTabLabel(moduleType)}</button
		>
	</nav>
	<div class="panel-main">
		{#if tab === 'entrants'}
			{#if moduleType === 'join'}
				<section class="join-ports">
					<h4>Gauche</h4>
					{#if joinLeftFields.length === 0}
						<p class="fields-meta">Reliez left.</p>
					{:else}
						<ul class="fields-list compact">
							{#each joinLeftFields as field, i}
								<li>
									<span class="idx">{i + 1}</span>
									<span class="fname" title={field.name}>{field.name}</span>
									<span class="ftype-ro">{FIELD_TYPE_LABELS[field.type] ?? field.type}</span>
								</li>
							{/each}
						</ul>
					{/if}
					<h4>Droite</h4>
					{#if joinRightFields.length === 0}
						<p class="fields-meta">Reliez right.</p>
					{:else}
						<ul class="fields-list compact">
							{#each joinRightFields as field, i}
								<li>
									<span class="idx">{i + 1}</span>
									<span class="fname" title={field.name}>{field.name}</span>
									<span class="ftype-ro">{FIELD_TYPE_LABELS[field.type] ?? field.type}</span>
								</li>
							{/each}
						</ul>
					{/if}
				</section>
			{:else if incomingFields.length === 0}
				<p class="fields-meta">Reliez une source.</p>
			{:else}
				<div class="incoming-mode" role="group" aria-label="Champs">
					<button
						type="button"
						class:active={incomingMode === 'all'}
						onclick={() => {
							incomingMode = 'all';
							onPersist();
						}}>Tous</button
					>
					<button
						type="button"
						class:active={incomingMode === 'include'}
						onclick={() => {
							incomingMode = 'include';
							onPersist();
						}}>Inclure</button
					>
					<button
						type="button"
						class:active={incomingMode === 'exclude'}
						onclick={() => {
							incomingMode = 'exclude';
							onPersist();
						}}>Exclure</button
					>
				</div>
				<ul class="fields-list compact">
					{#each incomingFields as field, i}
						<li>
							{#if incomingMode !== 'all'}
								<label class="check-row tight">
									<input
										type="checkbox"
										checked={fieldSelected(field.name)}
										onchange={() => onToggleIncomingField(field.name)}
									/>
									<span class="idx">{i + 1}</span>
									<span class="fname" title={field.name}>{field.name}</span>
									<span class="ftype-ro">{FIELD_TYPE_LABELS[field.type] ?? field.type}</span>
								</label>
							{:else}
								<span class="idx">{i + 1}</span>
								<span class="fname" title={field.name}>{field.name}</span>
								<span class="ftype-ro">{FIELD_TYPE_LABELS[field.type] ?? field.type}</span>
							{/if}
						</li>
					{/each}
				</ul>
			{/if}
		{:else if moduleType === 'filter'}
			<div class="filter-layout">
				<aside class="field-rail" aria-label="Champs">
					{#if incomingFields.length === 0}
						<p class="fields-meta">—</p>
					{:else}
						{#each incomingFields as field}
							<button
								type="button"
								class="field-chip"
								draggable="true"
								title={field.name}
								ondragstart={(e) => e.dataTransfer?.setData('text/plain', field.name)}
								onclick={() => insertFilterField(field.name)}>{field.name}</button
							>
						{/each}
					{/if}
				</aside>
				<div class="filter-main">
					<label>
						Langage
						<select class="compact" bind:value={filterLanguage} onchange={onPersist}>
							<option value="expression">Expression</option>
							<option value="javascript">JavaScript</option>
							<option value="python">Python</option>
							<option value="rust">Rust</option>
						</select>
					</label>
					<div class="code-label">
						<span>Expression</span>
						<CodeEditor
							bind:this={filterEditor}
							bind:value={filterExpression}
							language={filterLanguage}
							rows={8}
							placeholder={filterLanguage === 'javascript'
								? 'Number(row.quantite) > 0'
								: filterLanguage === 'python'
									? 'float(row["quantite"]) > 0'
									: filterLanguage === 'rust'
										? 'row.quantite > 0'
										: 'quantite > 0'}
							onblur={onPersist}
						/>
					</div>
				</div>
			</div>
		{:else if moduleType === 'switch'}
			<label>
				Champ
				<select class="compact" bind:value={switchField} onchange={onPersist}>
					<option value="">Choisir…</option>
					{#each incomingFields as field}
						<option value={field.name}>{field.name}</option>
					{/each}
				</select>
			</label>
			<div class="map-actions">
				<button type="button" class="ghost-btn" onclick={onAddSwitchCase}>+ Case</button>
			</div>
			<ul class="var-list">
				{#each switchCases as item, i}
					<li class="inline-row">
						<input
							type="text"
							placeholder="Valeur"
							value={item.value}
							oninput={(e) => onUpdateSwitchCase(i, (e.currentTarget as HTMLInputElement).value)}
							onblur={onPersist}
						/>
						<button
							type="button"
							class="unlink"
							aria-label="Retirer"
							onclick={() => onRemoveSwitchCase(i)}>×</button
						>
					</li>
				{/each}
			</ul>
		{:else if moduleType === 'if_else'}
			{#if incomingFields.length > 0}
				<div class="chip-row">
					{#each incomingFields as field}
						<button type="button" class="ghost-btn" onclick={() => onAppendIfExpr(field.name)}
							>{field.name}</button
						>
					{/each}
				</div>
			{/if}
			<label>
				Expression
				<textarea
					class="code-editor"
					rows="5"
					bind:value={ifExpression}
					onblur={onPersist}
					placeholder={'statut == "OK"'}
					spellcheck="false"
				></textarea>
			</label>
		{:else if moduleType === 'join'}
			<label>
				Type
				<select class="compact" bind:value={joinType} onchange={onPersist}>
					{#each JOIN_TYPES as jt}
						<option value={jt.value}>{jt.label}</option>
					{/each}
				</select>
			</label>
			<label>
				Clé gauche
				<select class="compact" bind:value={joinLeftKey} onchange={onPersist}>
					<option value="">Choisir…</option>
					{#each joinLeftFields as field}
						<option value={field.name}>{field.name}</option>
					{/each}
				</select>
			</label>
			<label>
				Clé droite
				<select class="compact" bind:value={joinRightKey} onchange={onPersist}>
					<option value="">Choisir…</option>
					{#each joinRightFields as field}
						<option value={field.name}>{field.name}</option>
					{/each}
				</select>
			</label>
			<label class="check-row">
				<input type="checkbox" bind:checked={joinPrefixRight} onchange={onJoinPrefixToggle} />
				Préfixe colonnes right
			</label>
			{#if joinPrefixRight}
				<label>
					Préfixe
					<input type="text" bind:value={joinRightPrefix} onblur={onPersist} />
				</label>
			{/if}
		{:else if moduleType === 'script'}
			<label>
				Langage
				<select class="compact" bind:value={scriptLanguage} onchange={onPersist}>
					<option value="javascript">JavaScript</option>
					<option value="python">Python</option>
					<option value="rust">Rust</option>
				</select>
			</label>
			<label>
				Mode
				<select class="compact" bind:value={scriptMode} onchange={onPersist}>
					<option value="row">Par ligne</option>
					<option value="batch">Toutes les lignes</option>
				</select>
			</label>
			<div class="code-label">
				<span>Source</span>
				<CodeEditor
					bind:this={scriptEditor}
					bind:value={scriptSource}
					language={scriptLanguage}
					rows={10}
					placeholder={scriptLanguage === 'python'
						? scriptMode === 'row'
							? 'output = dict(row)'
							: 'output = list(input)'
						: scriptLanguage === 'rust'
							? scriptMode === 'row'
								? '{ ...row }'
								: 'return rows;'
							: scriptMode === 'row'
								? 'return { ...row };'
								: 'return rows;'}
					onblur={onPersist}
				/>
			</div>
		{:else if moduleType === 'sort'}
			<div class="map-actions">
				<button type="button" class="ghost-btn" onclick={onAddSortKey}>+ Clé</button>
			</div>
			<ul class="var-list">
				{#each sortKeys as item, i}
					<li class="inline-row">
						<select
							class="compact"
							value={item.field}
							onchange={(e) =>
								onUpdateSortKey(i, { field: (e.currentTarget as HTMLSelectElement).value })}
						>
							<option value="">Champ…</option>
							{#each incomingFields as field}
								<option value={field.name}>{field.name}</option>
							{/each}
						</select>
						<select
							class="compact"
							value={item.dir}
							onchange={(e) =>
								onUpdateSortKey(i, {
									dir: (e.currentTarget as HTMLSelectElement).value as 'asc' | 'desc'
								})}
						>
							<option value="asc">asc</option>
							<option value="desc">desc</option>
						</select>
						<button
							type="button"
							class="unlink"
							aria-label="Retirer"
							onclick={() => onRemoveSortKey(i)}>×</button
						>
					</li>
				{/each}
			</ul>
		{:else if moduleType === 'deduplicate'}
			<label>
				Garder
				<select class="compact" bind:value={dedupeKeep} onchange={onPersist}>
					<option value="first">first</option>
					<option value="last">last</option>
				</select>
			</label>
			{#if incomingFields.length === 0}
				<p class="fields-meta">Reliez une source.</p>
			{:else}
				<ul class="fields-list compact">
					{#each incomingFields as field}
						<li>
							<label class="check-row tight">
								<input
									type="checkbox"
									checked={dedupeKeys.includes(field.name)}
									onchange={() => onToggleDedupeKey(field.name)}
								/>
								<span class="fname" title={field.name}>{field.name}</span>
							</label>
						</li>
					{/each}
				</ul>
			{/if}
		{:else if moduleType === 'aggregate'}
			<div class="subtabs" role="tablist" aria-label="Agrégat">
				<button
					type="button"
					role="tab"
					class:active={aggSubTab === 'groupby'}
					onclick={() => (aggSubTab = 'groupby')}>Group by</button
				>
				<button
					type="button"
					role="tab"
					class:active={aggSubTab === 'metrics'}
					onclick={() => (aggSubTab = 'metrics')}>Agrégats</button
				>
			</div>
			{#if aggSubTab === 'groupby'}
				{#if incomingFields.length === 0}
					<p class="fields-meta">Reliez une source.</p>
				{:else}
					<ul class="fields-list compact">
						{#each incomingFields as field}
							<li>
								<label class="check-row tight">
									<input
										type="checkbox"
										checked={aggGroupBy.includes(field.name)}
										onchange={() => onToggleGroupBy(field.name)}
									/>
									<span class="fname">{field.name}</span>
								</label>
							</li>
						{/each}
					</ul>
				{/if}
			{:else}
				<div class="map-actions">
					<button type="button" class="ghost-btn" onclick={onAddAggMetric}>+ Métrique</button>
				</div>
				<ul class="var-list">
					{#each aggMetrics as item, i}
						<li class="inline-row">
							<select
								class="compact"
								value={item.fn}
								onchange={(e) =>
									onUpdateAggMetric(i, {
										fn: (e.currentTarget as HTMLSelectElement).value as AggMetric['fn']
									})}
							>
								{#each AGG_FNS as fn}
									<option value={fn.value}>{fn.label}</option>
								{/each}
							</select>
							<select
								class="compact"
								value={item.field}
								onchange={(e) =>
									onUpdateAggMetric(i, { field: (e.currentTarget as HTMLSelectElement).value })}
							>
								<option value="">Champ…</option>
								{#each incomingFields as field}
									<option value={field.name}>{field.name}</option>
								{/each}
							</select>
							<input
								type="text"
								placeholder="Alias"
								value={item.as}
								oninput={(e) =>
									onUpdateAggMetric(i, { as: (e.currentTarget as HTMLInputElement).value })}
								onblur={onPersist}
							/>
							<button
								type="button"
								class="unlink"
								aria-label="Retirer"
								onclick={() => onRemoveAggMetric(i)}>×</button
							>
						</li>
					{/each}
				</ul>
			{/if}
		{:else}
			<!-- transform -->
			<div class="map-actions">
				<button type="button" class="ghost-btn" onclick={onAddTransformVar}>+ Variable</button>
			</div>
			<ul class="var-list">
				{#each transformVars as item, i}
					<li class="inline-row transform-row">
						<input
							type="text"
							placeholder="Nom"
							value={item.name}
							oninput={(e) =>
								onUpdateTransformVar(i, { name: (e.currentTarget as HTMLInputElement).value })}
							onblur={onPersist}
						/>
						<input
							type="text"
							class="expr"
							placeholder="Expression"
							value={item.expression}
							oninput={(e) =>
								onUpdateTransformVar(i, {
									expression: (e.currentTarget as HTMLInputElement).value
								})}
							onblur={onPersist}
						/>
						{#if incomingFields.length > 0}
							<select
								class="compact insert"
								aria-label="Insérer champ"
								onchange={(e) => {
									const v = (e.currentTarget as HTMLSelectElement).value;
									if (v) onInsertTransformExpr(i, v);
									(e.currentTarget as HTMLSelectElement).value = '';
								}}
							>
								<option value="">+</option>
								{#each incomingFields as field}
									<option value={field.name}>{field.name}</option>
								{/each}
							</select>
						{/if}
						<button
							type="button"
							class="unlink"
							aria-label="Retirer"
							onclick={() => onRemoveTransformVar(i)}>×</button
						>
					</li>
				{/each}
			</ul>
		{/if}
	</div>
</div>

<style>
	.panel-layout {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.55rem;
		min-height: 0;
		align-items: stretch;
	}
	.panel-main {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		min-width: 0;
	}
	.panel-tabs-vert {
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
		padding: 0.15rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: color-mix(in srgb, var(--paper-deep) 35%, white);
		align-self: start;
		min-width: 6.5rem;
	}
	.panel-tabs-vert button {
		border: 0;
		background: transparent;
		border-radius: 8px;
		padding: 0.4rem 0.45rem;
		cursor: pointer;
		font-size: 0.78rem;
		font-weight: 650;
		color: var(--ink-muted);
		text-align: left;
	}
	.panel-tabs-vert button.active {
		background: #fffdf8;
		color: var(--ink);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 30%, var(--line));
	}
	label {
		display: grid;
		gap: 0.3rem;
		font-size: 0.82rem;
		color: var(--ink-muted);
		max-width: 34rem;
	}
	label.code-label,
	div.code-label {
		display: grid;
		gap: 0.3rem;
		font-size: 0.82rem;
		color: var(--ink-muted);
		max-width: none;
	}
	input,
	select,
	textarea {
		width: 100%;
		border: 1px solid var(--line);
		border-radius: 8px;
		padding: 0.4rem 0.55rem;
		font: inherit;
		background: #fff;
		color: var(--ink);
	}
	select.compact {
		padding: 0.35rem 0.45rem;
	}
	.code-editor {
		font-family: ui-monospace, 'Cascadia Code', 'SF Mono', Menlo, monospace;
		font-size: 0.8rem;
		line-height: 1.45;
		resize: vertical;
		min-height: 8rem;
		max-width: none;
	}
	.ghost-btn {
		border: 1px solid var(--line);
		background: #fff;
		border-radius: 8px;
		padding: 0.3rem 0.5rem;
		cursor: pointer;
		font: inherit;
		font-size: 0.78rem;
	}
	.map-actions,
	.chip-row {
		display: flex;
		gap: 0.35rem;
		flex-wrap: wrap;
	}
	.fields-meta {
		margin: 0;
		font-size: 0.8rem;
		color: var(--ink-muted);
	}
	.fields-list {
		list-style: none;
		margin: 0;
		padding: 0;
		border: 1px solid var(--line);
		border-radius: 10px;
		overflow: auto;
		max-height: 14rem;
		background: #fff;
	}
	.fields-list li {
		display: grid;
		grid-template-columns: 1.6rem minmax(0, 1fr) auto;
		gap: 0.35rem;
		align-items: center;
		padding: 0.35rem 0.5rem;
		border-bottom: 1px solid color-mix(in srgb, var(--line) 60%, transparent);
	}
	.fields-list.compact li .check-row {
		display: grid;
		grid-template-columns: auto 1.6rem minmax(0, 1fr) auto;
		gap: 0.35rem;
		align-items: center;
		width: 100%;
		max-width: none;
	}
	.idx {
		color: var(--ink-muted);
		font-size: 0.72rem;
	}
	.fname {
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.ftype-ro {
		font-size: 0.72rem;
		color: var(--ink-muted);
	}
	.unlink {
		border: 0;
		background: transparent;
		cursor: pointer;
		font-size: 1.1rem;
		color: var(--ink-muted);
	}
	.check-row {
		display: flex !important;
		align-items: center;
		gap: 0.45rem;
		max-width: 34rem;
		color: var(--ink);
	}
	.check-row.tight {
		margin: 0;
	}
	.join-ports h4 {
		margin: 0.35rem 0 0.25rem;
		font-size: 0.75rem;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--ink-muted);
	}
	.var-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.inline-row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto auto;
		gap: 0.35rem;
		align-items: center;
		max-width: 40rem;
	}
	.inline-row.transform-row {
		grid-template-columns: 7rem minmax(0, 1fr) auto auto;
	}
	.inline-row .expr {
		min-width: 0;
	}
	.inline-row .insert {
		width: auto;
		min-width: 3rem;
	}
	.incoming-mode,
	.subtabs {
		display: inline-flex;
		border: 1px solid var(--line);
		border-radius: 8px;
		overflow: hidden;
		background: #fff;
		align-self: start;
	}
	.incoming-mode button,
	.subtabs button {
		border: 0;
		background: transparent;
		padding: 0.28rem 0.55rem;
		font-size: 0.75rem;
		font-weight: 650;
		cursor: pointer;
		color: var(--ink-muted);
	}
	.incoming-mode button.active,
	.subtabs button.active {
		background: color-mix(in srgb, var(--accent) 12%, white);
		color: var(--ink);
	}
	.filter-layout {
		display: grid;
		grid-template-columns: 7.5rem minmax(0, 1fr);
		gap: 0.55rem;
		min-height: 0;
	}
	.field-rail {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		max-height: 16rem;
		overflow: auto;
		padding: 0.25rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: #fff;
	}
	.field-chip {
		border: 1px solid var(--line);
		background: color-mix(in srgb, var(--paper-deep) 25%, white);
		border-radius: 8px;
		padding: 0.28rem 0.4rem;
		font-size: 0.72rem;
		font-weight: 650;
		cursor: grab;
		text-align: left;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.filter-main {
		display: flex;
		flex-direction: column;
		gap: 0.45rem;
		min-width: 0;
	}
</style>
