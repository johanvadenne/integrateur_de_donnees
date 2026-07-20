<svelte:options runes={false} />

<script lang="ts">
	// Monté par rete-svelte-plugin : mode legacy, cf. CanvasNode.
	/** Socket custom : pastille discrète qui grossit au survol (cible de connexion). */
	import type { ClassicPreset } from 'rete';

	export let data: ClassicPreset.Socket;
</script>

<div class="socket" title={data.name}></div>

<style>
	.socket {
		position: relative;
		z-index: 2;
		box-sizing: border-box;
		width: 14px;
		height: 14px;
		border: 2px solid var(--color-neutral-400);
		border-radius: 7px;
		background: var(--color-white);
		cursor: pointer;
		transition:
			border-color 0.1s,
			transform 0.1s;
	}
	.socket:hover {
		border-color: #0ea5e9;
		transform: scale(1.2);
	}
</style>
