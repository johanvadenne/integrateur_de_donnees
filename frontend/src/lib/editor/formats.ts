/** Manifest formats I/O par connecteur (FT-22). */
export type FormatId = 'csv' | 'json' | 'jsonl' | 'raw';

export const FORMATS_BY_CONNECTOR: Record<string, FormatId[]> = {
	file: ['csv', 'json', 'jsonl', 'raw'],
	ftp: ['csv', 'json', 'jsonl', 'raw'],
	sftp: ['csv', 'json', 'jsonl', 'raw']
};

export const FORMAT_LABELS: Record<FormatId, string> = {
	csv: 'CSV',
	json: 'JSON',
	jsonl: 'JSONL',
	raw: 'Texte'
};

export function formatsForConnector(connectorType: string | null | undefined): FormatId[] {
	if (!connectorType) return [];
	return FORMATS_BY_CONNECTOR[connectorType] ?? [];
}

export function formatNeedsSeparators(format: string): boolean {
	return format === 'csv' || format === 'raw';
}
