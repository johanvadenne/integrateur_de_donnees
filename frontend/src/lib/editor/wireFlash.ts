/** Flash canvas court sur refus de câblage (FT-17 / FT-24 P4). */

export type WireFlashHandle = {
	show: (message: string) => void;
	clear: () => void;
	destroy: () => void;
};

export function createWireFlash(
	setMessage: (message: string | null) => void,
	ttlMs = 2200
): WireFlashHandle {
	let timer: ReturnType<typeof setTimeout> | null = null;

	return {
		show(message: string) {
			setMessage(message);
			if (timer) clearTimeout(timer);
			timer = setTimeout(() => {
				setMessage(null);
				timer = null;
			}, ttlMs);
		},
		clear() {
			if (timer) clearTimeout(timer);
			timer = null;
			setMessage(null);
		},
		destroy() {
			if (timer) clearTimeout(timer);
			timer = null;
		}
	};
}
