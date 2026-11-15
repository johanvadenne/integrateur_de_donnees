import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vitest/config';

const root = path.dirname(fileURLToPath(import.meta.url));

export default defineConfig({
	resolve: {
		alias: {
			'#lib': path.join(root, 'src/lib'),
			'#lib/': path.join(root, 'src/lib/')
		}
	},
	esbuild: {
		tsconfigRaw: {
			compilerOptions: {
				target: 'ESNext',
				module: 'ESNext',
				moduleResolution: 'bundler',
				strict: true,
				skipLibCheck: true
			}
		}
	},
	test: {
		include: ['src/**/*.test.ts'],
		environment: 'node',
		pool: 'forks',
		poolOptions: { forks: { singleFork: true } }
	}
});
