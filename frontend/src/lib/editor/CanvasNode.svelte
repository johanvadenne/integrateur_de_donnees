<svelte:options runes={false} />

<script lang="ts">
	import type { ClassicPreset } from 'rete';

	import { clipboardSourceId } from './clipboard-ui';
	import { linkTargetId } from './link-ui';
	import { moduleDef } from './catalog';
	import ModuleIcon from './ModuleIcon.svelte';
	import type { FlowEditorNode } from './rete';

	export let data: FlowEditorNode & { selected?: boolean };
	export let emit: (props: unknown) => void;

	function sortByIndex<K, I extends undefined | { index?: number }>(entries: [K, I][]) {
		return [...entries].sort((a, b) => ((a[1] && a[1].index) || 0) - ((b[1] && b[1].index) || 0));
	}

	$: inputs = sortByIndex(Object.entries(data.inputs));
	$: outputs = sortByIndex(Object.entries(data.outputs));
	$: kindLabel = moduleDef(data.nodeType).label;
	$: title = String(data.config?.label ?? data.label);
	$: clipped = $clipboardSourceId === data.id;
	$: linkTarget = $linkTargetId === data.id;
	$: fileName = (() => {
		const path = String(data.config?.path ?? '').trim();
		if (!path) return '';
		const parts = path.split(/[/\\]/).filter(Boolean);
		return parts[parts.length - 1] ?? path;
	})();
	$: portRows = Math.max(inputs.length, outputs.length, 1);
	$: caseLabels = (() => {
		if (data.nodeType !== 'switch') return {} as Record<string, string>;
		const cases = Array.isArray(data.config?.cases) ? data.config.cases : [];
		const map: Record<string, string> = { default: 'default' };
		cases.forEach((c, i) => {
			const value =
				c && typeof c === 'object' && 'value' in c
					? String((c as { value?: unknown }).value ?? '').trim()
					: '';
			map[`case_${i}`] = value || `case_${i}`;
		});
		return map;
	})();
	$: sheetLabels = (() => {
		const sheets = Array.isArray(data.config?.sheets) ? data.config.sheets : [];
		const map: Record<string, string> = {};
		sheets.forEach((s, i) => {
			const name = String(s ?? '').trim();
			if (name) map[`sheet_${i}`] = name;
		});
		return map;
	})();
	$: hasSheetPorts = Object.keys(sheetLabels).length >= 2;
	$: showPortLabels =
		data.nodeType === 'switch' ||
		data.nodeType === 'if_else' ||
		data.nodeType === 'join' ||
		hasSheetPorts;

	function outLabel(key: string): string {
		if (data.nodeType === 'switch') return caseLabels[key] ?? key;
		if (hasSheetPorts) return sheetLabels[key] ?? key;
		return key;
	}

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
</script>

<div
	class="pnode"
	class:selected={data.selected}
	class:clipped
	class:link-target={linkTarget}
	class:tall={portRows > 1}
	style:width="{data.width}px"
	style:--accent={data.accent}
	style:--rows={portRows}
	data-testid="node"
	data-clipped={clipped ? 'true' : undefined}
>
	<div class="accent"></div>
	{#if clipped}
		<span class="clip-badge" title="Presse-papiers (Ctrl+V)" aria-hidden="true">
			<svg viewBox="0 0 24 24"
				><path
					fill="currentColor"
					d="M16 1H4c-1.1 0-2 .9-2 2v14h2V3h12V1zm3 4H8c-1.1 0-2 .9-2 2v14c0 1.1.9 2 2 2h11c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm0 16H8V7h11v14z"
				/></svg
			>
		</span>
	{/if}
	<div class="body">
		<span class="kind-row">
			<span class="role-icon" style:color={data.accent}>
				<ModuleIcon type={data.nodeType} />
			</span>
			<span class="kind">{kindLabel}</span>
		</span>
		<span class="label" title={title}>{title}</span>
		{#if fileName}
			<span class="file" title={String(data.config?.path ?? '')}>{fileName}</span>
		{/if}
	</div>

	<div class="ports">
		<div class="col in">
			{#each inputs as [key, input] (key)}
				<div class="port in" title={key}>
					<span class="holder" use:socketRef={{ side: 'input', key, payload: input?.socket }}
					></span>
					{#if showPortLabels}
						<span class="port-label">{key}</span>
					{/if}
				</div>
			{/each}
		</div>
		<div class="col out">
			{#each outputs as [key, output] (key)}
				<div class="port out" title={outLabel(key)}>
					{#if showPortLabels}
						<span class="port-label">{outLabel(key)}</span>
					{/if}
					<span class="holder" use:socketRef={{ side: 'output', key, payload: output?.socket }}
					></span>
				</div>
			{/each}
		</div>
	</div>
</div>

<style>
	.pnode {
		position: relative;
		box-sizing: border-box;
		min-height: 108px;
		border: 1px solid #c9c0b0;
		border-radius: 12px;
		background: #fffdf8;
		box-shadow: 0 8px 20px rgba(20, 32, 28, 0.08);
		overflow: visible;
		user-select: none;
		display: flex;
		flex-direction: column;
	}

	.pnode.tall {
		min-height: calc(108px + (var(--rows, 1) - 1) * 18px);
	}

	.pnode.selected {
		border-color: var(--accent);
		box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 35%, transparent);
	}

	.pnode.clipped {
		border-color: color-mix(in srgb, var(--accent) 55%, #c9c0b0);
	}

	.pnode.link-target {
		border-color: var(--accent);
		box-shadow:
			0 0 0 2px color-mix(in srgb, var(--accent) 45%, transparent),
			0 0 0 5px color-mix(in srgb, var(--accent) 18%, transparent);
	}

	.clip-badge {
		position: absolute;
		top: -0.35rem;
		right: -0.35rem;
		z-index: 4;
		display: grid;
		place-items: center;
		width: 1.35rem;
		height: 1.35rem;
		border-radius: 999px;
		background: var(--accent);
		color: #f7fff9;
		box-shadow: 0 2px 6px rgba(20, 32, 28, 0.18);
		pointer-events: none;
	}

	.clip-badge svg {
		width: 0.78rem;
		height: 0.78rem;
		display: block;
	}

	.accent {
		height: 4px;
		border-radius: 12px 12px 0 0;
		background: var(--accent);
		flex-shrink: 0;
	}

	.body {
		display: grid;
		gap: 0.15rem;
		padding: 0.45rem 1rem 0.45rem;
		box-sizing: border-box;
		min-width: 0;
		flex: 1 1 auto;
	}

	.kind-row {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		min-width: 0;
	}

	.role-icon {
		display: grid;
		place-items: center;
		flex-shrink: 0;
	}

	.kind {
		font-size: 0.68rem;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: #4a5c54;
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.label {
		font-weight: 650;
		font-size: 0.95rem;
		color: #14201c;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.file {
		font-size: 0.72rem;
		color: #4a5c54;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.ports {
		position: absolute;
		inset: 0;
		display: flex;
		justify-content: space-between;
		align-items: stretch;
		gap: 0.5rem;
		padding: 0;
		box-sizing: border-box;
		pointer-events: none;
	}

	.col {
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 6px;
		min-width: 0;
		height: 100%;
		align-self: stretch;
	}

	.col.in {
		align-items: flex-start;
	}

	.col.out {
		align-items: flex-end;
	}

	.port {
		display: flex;
		align-items: center;
		gap: 0.2rem;
		height: 14px;
		pointer-events: auto;
	}

	.port.in {
		margin-left: -7px;
	}

	.port.out {
		justify-content: flex-end;
		margin-right: -7px;
	}

	.port-label {
		font-size: 0.62rem;
		font-weight: 650;
		color: #4a5c54;
		max-width: 4.2rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.holder {
		display: inline-flex;
		flex: none;
		width: 14px;
		height: 14px;
	}
</style>
