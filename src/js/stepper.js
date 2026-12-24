// The number box with small up / down buttons on its right, as in the settings' long-press time.

const ARROW = {
  up: '<svg viewBox="0 0 10 6" width="8" height="5" aria-hidden="true"><path d="M1 5 5 1l4 4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  down: '<svg viewBox="0 0 10 6" width="8" height="5" aria-hidden="true"><path d="m1 1 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>',
};

/**
 * Puts `input` (type=number, with min/max/step) in a stepper. A button press moves the value one step
 * within min/max and then calls `onStep()`, which saves it the same way typing does.
 */
export function stepper(input, { upLabel, downLabel, onStep }) {
  const box = document.createElement('div');
  box.className = 'settings-stepper';
  input.className = `${input.className ?? ''} settings-num`.trim();
  box.append(input);
  for (const [move, label, svg] of [['stepUp', upLabel, ARROW.up], ['stepDown', downLabel, ARROW.down]]) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.setAttribute('aria-label', label);
    btn.innerHTML = svg;
    btn.addEventListener('click', () => {
      const before = input.value;
      input[move]();
      // At min or max nothing changes: no save (it would drop the undo).
      if (input.value !== before) onStep();
    });
    box.append(btn);
  }
  return box;
}
