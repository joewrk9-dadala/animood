import { useRef } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";

export default function FloatingIcon({ expand }: { expand: () => void }) {
  const start = useRef<[number, number] | null>(null);
  const dragged = useRef(false);
  return (
    <button
      className="floatingIcon"
      title="展開 Animood"
      aria-label="展開 Animood"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        start.current = [e.screenX, e.screenY];
        dragged.current = false;
      }}
      onPointerMove={(e) => {
        if (!start.current || !(e.buttons & 1)) return;
        const [x, y] = start.current;
        if (Math.hypot(e.screenX - x, e.screenY - y) < 4) return;
        start.current = null;
        dragged.current = true;
        void getCurrentWindow().startDragging();
      }}
      onPointerUp={() => {
        start.current = null;
      }}
      onPointerCancel={() => {
        start.current = null;
      }}
      onClick={(e) => {
        if (!dragged.current || !e.detail) expand();
      }}
    >
      <img src="/animood.png" alt="" draggable={false} />
    </button>
  );
}
