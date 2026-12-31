// The language Patty speaks (Settings). Each one goes by its own name, so that it is found by who reads no other.

export const LANGUAGES = [{ id: 'en', name: 'English' }, { id: 'ja', name: '日本語' }];

/** The language of the computer first, then the others by name. Not the chosen one first: the buttons would change places. */
export const inOrder = system => [...LANGUAGES].sort((a, b) => (b.id === system) - (a.id === system));
