import { describe, expect, it } from 'vitest';

import {
	ioReadOutputPorts,
	normalizeSheetNames,
	xlsxSheetOutputPorts
} from './catalog';

describe('xlsxSheetOutputPorts', () => {
	it('returns null for 0 or 1 sheet', () => {
		expect(xlsxSheetOutputPorts([])).toBeNull();
		expect(xlsxSheetOutputPorts(['clients'])).toBeNull();
		expect(xlsxSheetOutputPorts(['  '])).toBeNull();
	});

	it('returns sheet_i ports for ≥2 sheets', () => {
		expect(xlsxSheetOutputPorts(['clients', 'commandes'])).toEqual(['sheet_0', 'sheet_1']);
		expect(xlsxSheetOutputPorts(['a', 'b', 'c'])).toEqual(['sheet_0', 'sheet_1', 'sheet_2']);
	});
});

describe('normalizeSheetNames', () => {
	it('trims and drops empties', () => {
		expect(normalizeSheetNames([' a ', '', 'b', '  '])).toEqual(['a', 'b']);
		expect(normalizeSheetNames(null)).toEqual([]);
		expect(normalizeSheetNames('x')).toEqual([]);
	});
});

describe('ioReadOutputPorts', () => {
	it('only for read spreadsheet formats with ≥2 sheets', () => {
		expect(
			ioReadOutputPorts('source', { format: 'xlsx', sheets: ['a', 'b'] })
		).toEqual(['sheet_0', 'sheet_1']);
		expect(
			ioReadOutputPorts('source', { format: 'xls', sheets: ['a', 'b'] })
		).toEqual(['sheet_0', 'sheet_1']);
		expect(
			ioReadOutputPorts('source', { format: 'ods', sheets: ['a', 'b'] })
		).toEqual(['sheet_0', 'sheet_1']);
		expect(ioReadOutputPorts('source', { format: 'csv', sheets: ['a', 'b'] })).toBeNull();
		expect(ioReadOutputPorts('source', { format: 'xlsx', sheets: ['a'] })).toBeNull();
		expect(
			ioReadOutputPorts('target', { format: 'xlsx', sheets: ['a', 'b'] })
		).toBeNull();
		expect(
			ioReadOutputPorts('connection', {
				mode: 'read',
				format: 'xlsx',
				sheets: ['x', 'y']
			})
		).toEqual(['sheet_0', 'sheet_1']);
		expect(
			ioReadOutputPorts('connection', {
				mode: 'write',
				format: 'xlsx',
				sheets: ['x', 'y']
			})
		).toBeNull();
	});
});
