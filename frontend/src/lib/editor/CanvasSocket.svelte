<svelte:options runes={false} />

<script lang="ts">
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
		border: 2px solid #9aa89f;
		border-radius: 7px;
		background: #fffdf8;
		cursor: crosshair;
	}

	.socket:hover {
		border-color: #0f6e56;
		background: color-mix(in srgb, #0f6e56 12%, #fffdf8);
	}
</style>
