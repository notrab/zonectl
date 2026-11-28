let message = $state<string | null>(null);
let timer: ReturnType<typeof setTimeout> | undefined;

export const toast = {
	get message() {
		return message;
	},
	show(text: string) {
		message = text;
		clearTimeout(timer);
		timer = setTimeout(() => (message = null), 1600);
	}
};

export async function copy(text: string) {
	if (!navigator.clipboard?.writeText) {
		toast.show("Copy isn't available here");
		return;
	}
	try {
		await navigator.clipboard.writeText(text);
		toast.show('Copied');
	} catch {
		toast.show('Copy failed: select the text instead');
	}
}
