import { describe, expect, it } from 'vitest';

import { rejectWireMessage, type WireNode } from './wireRules';

function sourceNode(outputs: string[]): WireNode {
	const out: Record<string, unknown> = {};
	for (const p of outputs) out[p] = {};
	return {
		id: 'src',
		nodeType: 'source',
		outputs: out,
		inputs: {},
		config: { format: 'xlsx', sheets: ['clients', 'commandes'] }
	};
}

function filterNode(): WireNode {
	return {
		id: 'f1',
		nodeType: 'filter',
		outputs: { output: {} },
		inputs: { input: {} }
	};
}

describe('rejectWireMessage sheet ports', () => {
	it('allows one edge per sheet port', () => {
		const src = sourceNode(['sheet_0', 'sheet_1']);
		const f = filterNode();
		expect(
			rejectWireMessage(
				src,
				f,
				{ source: 'src', target: 'f1', sourceOutput: 'sheet_0', targetInput: 'input' },
				[]
			)
		).toBeNull();
		expect(
			rejectWireMessage(
				src,
				f,
				{ source: 'src', target: 'f1', sourceOutput: 'sheet_0', targetInput: 'input' },
				[{ source: 'src', target: 'f1', sourceOutput: 'sheet_0', targetInput: 'input' }]
			)
		).toMatch(/déjà relié/);
	});

	it('allows second sheet port while first is busy', () => {
		const src = sourceNode(['sheet_0', 'sheet_1']);
		const f = filterNode();
		expect(
			rejectWireMessage(
				src,
				{ ...f, id: 'f2' },
				{ source: 'src', target: 'f2', sourceOutput: 'sheet_1', targetInput: 'input' },
				[{ source: 'src', target: 'f1', sourceOutput: 'sheet_0', targetInput: 'input' }]
			)
		).toBeNull();
	});
});
