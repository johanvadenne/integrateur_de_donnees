import { describe, expect, it } from 'vitest';

import {
	cronOccurrencesBetween,
	monthUtcRange,
	normalizeCronFive
} from './cronOccurrences.js';

describe('normalizeCronFive', () => {
	it('passes through 5 fields', () => {
		expect(normalizeCronFive('*/15 * * * *')).toBe('*/15 * * * *');
	});
	it('strips seconds', () => {
		expect(normalizeCronFive('0 */5 * * * *')).toBe('*/5 * * * *');
	});
});

describe('cronOccurrencesBetween', () => {
	it('every 15 minutes in one UTC day', () => {
		const start = new Date(Date.UTC(2026, 0, 1, 0, 0, 0));
		const end = new Date(Date.UTC(2026, 0, 1, 23, 59, 0));
		const occ = cronOccurrencesBetween('*/15 * * * *', start, end);
		expect(occ.length).toBe(96);
		expect(occ[0]?.getUTCMinutes()).toBe(0);
		expect(occ[1]?.getUTCMinutes()).toBe(15);
	});

	it('respects month boundary', () => {
		const { start, end } = monthUtcRange(2026, 1);
		const occ = cronOccurrencesBetween('0 9 * * *', start, end);
		expect(occ.length).toBe(28);
		occ.forEach((d) => {
			expect(d.getUTCMonth()).toBe(1);
			expect(d.getUTCHours()).toBe(9);
			expect(d.getUTCMinutes()).toBe(0);
		});
	});
});