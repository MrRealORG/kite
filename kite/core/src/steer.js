// Map a desktop keystroke to the game's existing left/right tap input.
window.addEventListener('keydown', (e) => {
  if (e.altKey || e.ctrlKey || e.metaKey || !document.body) return;
  const left = e.code === 'ArrowLeft' || e.code === 'KeyA';
  if (!left && e.code !== 'ArrowRight' && e.code !== 'KeyD') return;
  e.preventDefault();
  document.body.dispatchEvent(new MouseEvent('click', {
    bubbles: true, clientX: innerWidth * (left ? 0.25 : 0.75), clientY: innerHeight / 2
  }));
});
