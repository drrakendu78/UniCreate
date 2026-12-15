import { getCurrentWindow } from "@tauri-apps/api/window";
import { cn } from "@/lib/utils";

type ResizeDirection = Parameters<ReturnType<typeof getCurrentWindow>["startResizeDragging"]>[0];

/** The corners come last: they lie over the ends of the sides. */
const borders: [ResizeDirection, string][] = [
  ["North", "inset-x-0 top-0 h-1 cursor-ns-resize"],
  ["South", "inset-x-0 bottom-0 h-1 cursor-ns-resize"],
  ["West", "inset-y-0 left-0 w-1 cursor-ew-resize"],
  ["East", "inset-y-0 right-0 w-1 cursor-ew-resize"],
  ["NorthWest", "left-0 top-0 h-2.5 w-2.5 cursor-nwse-resize"],
  ["NorthEast", "right-0 top-0 h-2.5 w-2.5 cursor-nesw-resize"],
  ["SouthWest", "bottom-0 left-0 h-2.5 w-2.5 cursor-nesw-resize"],
  ["SouthEast", "bottom-0 right-0 h-2.5 w-2.5 cursor-nwse-resize"],
];

/** The window has no frame, and the page covers it up to its edges: these are dragged instead. */
export function ResizeBorders() {
  return borders.map(([direction, position]) => (
    <div key={direction} data-resize={direction} className={cn("fixed z-[70]", position)}
      onMouseDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        void getCurrentWindow().startResizeDragging(direction);
      }} />
  ));
}
