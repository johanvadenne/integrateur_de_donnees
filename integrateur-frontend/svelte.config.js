import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** @type {import('@sveltejs/kit').Config} */
const config = {
	preprocess: vitePreprocess(),
	kit: {
		// SPA statique : servie par nginx (docker) et embarquée telle quelle
		// dans l'application desktop Tauri (T-145)
		adapter: adapter({ fallback: 'index.html' })
	}
};

export default config;
