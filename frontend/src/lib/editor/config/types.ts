export type FieldType = 'string' | 'integer' | 'number' | 'boolean' | 'date';
export type FieldDef = { name: string; type: FieldType };
export type TransformVar = { name: string; expression: string };
export type SwitchCase = { value: string };
export type JoinType = 'inner' | 'left' | 'right' | 'full' | 'union';
export type SortKey = { field: string; dir: 'asc' | 'desc' };
export type AggMetric = {
	fn: 'count' | 'sum' | 'avg' | 'min' | 'max';
	field: string;
	as: string;
};
export type ProcessTab = 'entrants' | 'config';
export type IncomingMode = 'all' | 'include' | 'exclude';

export const JOIN_TYPES: { value: JoinType; label: string }[] = [
	{ value: 'inner', label: 'Inner' },
	{ value: 'left', label: 'Left' },
	{ value: 'right', label: 'Right' },
	{ value: 'full', label: 'Full' },
	{ value: 'union', label: 'Union' }
];

export const AGG_FNS: { value: AggMetric['fn']; label: string }[] = [
	{ value: 'count', label: 'count' },
	{ value: 'sum', label: 'sum' },
	{ value: 'avg', label: 'avg' },
	{ value: 'min', label: 'min' },
	{ value: 'max', label: 'max' }
];

export const FIELD_TYPE_LABELS: Record<FieldType, string> = {
	string: 'Texte',
	integer: 'Entier',
	number: 'Nombre',
	boolean: 'Bool',
	date: 'Date'
};
