<script lang="ts">
	import type { ExecutionNodeLog } from '#lib/api/types.js';
	import { formatWhen } from './status';

	let { nodes }: { nodes: ExecutionNodeLog[] } = $props();

	let open = $state<Record<string, boolean>>({});

	function toggle(id: string) {
		open = { ...open, [id]: !open[id] };
	}

	$effect(() => {
		const next: Record<string, boolean> = {};
		for (const n of nodes) {
			if (open[n.node_id] === undefined) {
				next[n.node_id] = n.status === 'failed' || nodes.length <= 8;
			}
		}
		if (Object.keys(next).length) open = { ...open, ...next };
	});
</script>

{#if nodes.length === 0}
	<p class="empty">Aucun log.</p>
{:else}
	<ul class="tree">
		{#each nodes as node (node.node_id)}
			<li class:failed={node.status === 'failed'}>
				<button type="button" class="node-head" onclick={() => toggle(node.node_id)}>
					<span class="chev" aria-hidden="true">{open[node.node_id] ? '▾' : '▸'}</span>
					<span class="label">{node.label || node.node_id}</span>
					<span class="meta">{node.node_type} · {node.status}</span>
				</button>
				{#if open[node.node_id]}
					<ul class="events">
						{#each node.events as ev, i (`${node.node_id}-${i}`)}
							<li class:error={ev.level === 'error'} class:warn={ev.level === 'warn'}>
								<span class="at">{formatWhen(ev.at)}</span>
								<span class="msg">{ev.message}</span>
							</li>
						{/each}
					</ul>
				{/if}
			</li>
		{/each}
	</ul>
{/if}

<style>
	.empty {
		margin: 0;
		color: var(--ink-muted);
		font-size: 0.9rem;
	}
	.tree {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
	}
	.node-head {
		width: 100%;
		display: flex;
		align-items: baseline;
		gap: 0.4rem;
		border: 1px solid var(--line);
		background: var(--surface);
		border-radius: 8px;
		padding: 0.4rem 0.55rem;
		cursor: pointer;
		text-align: left;
		color: inherit;
	}
	.failed .node-head {
		border-color: var(--danger);
	}
	.chev {
		width: 1rem;
		color: var(--ink-muted);
	}
	.label {
		font-weight: 600;
		flex: 1;
		min-width: 0;
	}
	.meta {
		font-size: 0.75rem;
		color: var(--ink-muted);
	}
	.events {
		list-style: none;
		margin: 0.25rem 0 0.35rem 1.1rem;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.2rem;
	}
	.events li {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.45rem;
		font-size: 0.82rem;
		padding: 0.25rem 0.4rem;
		border-radius: 6px;
		background: rgba(20, 32, 28, 0.03);
	}
	.events li.error {
		background: rgba(155, 44, 44, 0.08);
		color: var(--danger);
	}
	.events li.warn {
		background: rgba(180, 120, 40, 0.1);
	}
	.at {
		color: var(--ink-muted);
		white-space: nowrap;
	}
</style>
