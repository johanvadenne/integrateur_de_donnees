/**
 * Libellés des valeurs techniques venues de l'API (audit UX) : statuts
 * d'exécution, types de déclencheur, capacités d'une connexion. L'interface
 * affichait jusqu'ici les valeurs brutes (« error », « manual », « both »).
 *
 * Repli volontaire sur la valeur brute quand elle est inconnue : un nouveau
 * statut côté serveur reste lisible au lieu de disparaître.
 */

type Translate = (key: string) => string;

function label(t: Translate, prefix: string, value: string | null | undefined): string {
	if (!value) return '—';
	const translated = t(`${prefix}.${value}`);
	return translated === `${prefix}.${value}` ? value : translated;
}

/** « error » → « Échec ». */
export function statusLabel(t: Translate, status: string | null | undefined): string {
	return label(t, 'status', status);
}

/** « file_watcher » → « Fichier déposé ». */
export function triggerLabel(t: Translate, trigger: string | null | undefined): string {
	return label(t, 'trigger', trigger);
}

/** « both » → « Lecture et écriture ». */
export function capabilityLabel(t: Translate, capability: string | null | undefined): string {
	return label(t, 'cap', capability);
}
