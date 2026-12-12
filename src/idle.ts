export function watchIdle(
  target: EventTarget,
  seconds: number,
  collapse: () => void,
) {
  const events = [
    "pointermove",
    "pointerdown",
    "pointerup",
    "wheel",
    "keydown",
    "input",
    "focus",
    "activity",
  ];
  let timer: ReturnType<typeof setTimeout>;
  function reset() {
    clearTimeout(timer);
    timer = setTimeout(collapse, seconds * 1000);
  }
  for (const event of events) target.addEventListener(event, reset);
  reset();
  return () => {
    clearTimeout(timer);
    for (const event of events) target.removeEventListener(event, reset);
  };
}
