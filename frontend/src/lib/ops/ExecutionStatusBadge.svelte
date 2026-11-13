<script lang="ts">
	import { statusLabel } from './status';

	let { status }: { status: string } = $props();
</script>

<span class="badge" data-status={status}>{statusLabel(status)}</span>

<style>
	.badge {
		display: inline-flex;
		align-items: center;
		padding: 0.15rem 0.45rem;
		border-radius: 999px;
		font-size: 0.75rem;
		font-weight: 600;
		border: 1px solid var(--line);
		background: var(--paper-deep);
		color: var(--ink);
		white-space: nowrap;
	}
	.badge[data-status='queued'] {
		background: #ebe6dc;
	}
	.badge[data-status='running'] {
		background: rgba(15, 110, 86, 0.15);
		border-color: var(--accent);
		color: var(--accent-hover);
	}
	.badge[data-status='succeeded'] {
		background: rgba(15, 110, 86, 0.2);
		border-color: var(--accent);
		color: var(--accent-hover);
	}
	.badge[data-status='failed'] {
		background: rgba(155, 44, 44, 0.12);
		border-color: var(--danger);
		color: var(--danger);
	}
	.badge[data-status='cancelled'] {
		color: var(--ink-muted);
	}
</style>
