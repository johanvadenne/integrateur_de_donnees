import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		tailwindcss(),
		sveltekit({
			// svelte.config.js est ignoré quand des options sont passées ici :
			// le préprocesseur doit donc être déclaré dans CE fichier (SCSS des
			// composants rete-svelte-plugin notamment).
			preprocess: [vitePreprocess()],

			compilerOptions: {
				// Force runes mode for the project, except for libraries. Can be removed in svelte 6.
				runes: ({ filename }) => {
					const parts = filename.split(/[/\\]/);
					if (parts.includes('node_modules')) return undefined;
					// Composants montés par rete-svelte-plugin (hors arbre de l'app) :
					// mode legacy requis — les props y sont réassignées avec la même
					// référence à chaque area.update(), ce que les runes ignorent.
					if (/^Canvas\w+\.svelte$/.test(parts[parts.length - 1])) return undefined;
					return true;
				}
			},

			// Build statique en SPA (servi par Nginx en prod, embarqué par Tauri en desktop)
			adapter: adapter({ fallback: 'index.html' })
		})
	]
});
