import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		sveltekit({
			adapter: adapter({
				fallback: 'index.html'
			}),
			prerender: {
				entries: []
			},
			// rete-svelte-plugin ships SCSS in Svelte styles; keep preprocess for that.
			preprocess: vitePreprocess(),
			dynamicCompileOptions({ filename }) {
				const parts = filename.split(/[/\\]/);
				if (parts.includes('node_modules')) return;
				// Canvas* montés par rete-svelte-plugin : legacy (pas de runes).
				if (/^Canvas\w+\.svelte$/.test(parts[parts.length - 1])) {
					return { runes: false };
				}
				return { runes: true };
			}
		})
	],
	server: {
		port: 5173,
		proxy: {
			'/api': {
				target: 'http://127.0.0.1:8080',
				changeOrigin: true
			}
		}
	}
});
