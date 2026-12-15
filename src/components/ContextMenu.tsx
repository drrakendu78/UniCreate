import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useT, type TranslationKey } from "@/lib/i18n";
import { errorText } from "@/lib/backend-errors";
import { cn } from "@/lib/utils";
import { useToastStore } from "@/stores/toast-store";

/** Same list as `EditAction` in `src-tauri/src/edit_menu.rs`. */
type EditAction = "undo" | "redo" | "cut" | "copy" | "paste" | "pastePlain" | "selectAll";

interface Entry {
  label: TranslationKey;
  shortcut?: string;
  disabled?: boolean;
  run: () => Promise<unknown>;
}

interface OpenMenu {
  x: number;
  y: number;
  /** A line is drawn between the groups. */
  groups: Entry[][];
}

const edit = (label: TranslationKey, action: EditAction, shortcut?: string, disabled = false): Entry =>
  ({ label, shortcut, disabled, run: () => invoke("edit", { action }) });

/** What makes sense for the place that was clicked. Nothing: no menu opens. */
function entriesFor(target: Element): Entry[][] {
  const field = target.closest<HTMLInputElement | HTMLTextAreaElement>("input:not([type=checkbox]), textarea");
  if (field) {
    const none = field.selectionStart === field.selectionEnd;
    const fixed = field.readOnly || field.disabled;
    const copy = edit("menu.copy", "copy", "Ctrl+C", none);
    const selectAll = edit("menu.selectAll", "selectAll", "Ctrl+A", !field.value);
    if (fixed) return [[copy], [selectAll]];
    return [
      [
        edit("menu.undo", "undo", "Ctrl+Z", !document.queryCommandEnabled("undo")),
        edit("menu.redo", "redo", "Ctrl+Shift+Z", !document.queryCommandEnabled("redo")),
      ],
      [
        edit("menu.cut", "cut", "Ctrl+X", none),
        copy,
        edit("menu.paste", "paste", "Ctrl+V"),
        edit("menu.pastePlain", "pastePlain", "Ctrl+Shift+V"),
      ],
      [selectAll],
    ];
  }

  const groups: Entry[][] = [];
  const link = target.closest<HTMLAnchorElement>("a[href]");
  if (link) groups.push([{ label: "menu.copyLink", run: () => navigator.clipboard.writeText(link.href) }]);
  if (getSelection()?.toString()) groups.push([edit("menu.copy", "copy", "Ctrl+C")]);
  return groups;
}

/** The context menu of the app, in place of the one of Chromium. */
export function ContextMenu() {
  const t = useT();
  const addToast = useToastStore((s) => s.addToast);
  const [menu, setMenu] = useState<OpenMenu | null>(null);
  const [active, setActive] = useState(-1);
  const ref = useRef<HTMLDivElement>(null);
  const entries = menu?.groups.flat() ?? [];

  const run = useCallback((entry: Entry | undefined) => {
    if (!entry || entry.disabled) return;
    setMenu(null);
    entry.run().catch((e) => addToast(errorText(e), "error"));
  }, [addToast]);

  useEffect(() => {
    const open = (e: MouseEvent) => {
      e.preventDefault();
      if (!(e.target instanceof Element) || ref.current?.contains(e.target)) return;
      const groups = entriesFor(e.target);
      setActive(-1);
      setMenu(groups.length ? { x: e.clientX, y: e.clientY, groups } : null);
    };
    window.addEventListener("contextmenu", open);
    return () => window.removeEventListener("contextmenu", open);
  }, []);

  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(null);
    const closeOutside = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) close(); };
    // The field keeps the focus, so the keys are caught before they reach it.
    const onKey = (e: KeyboardEvent) => {
      const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
      if (step) {
        let next = active < 0 && step < 0 ? 0 : active;
        do next = (next + step + entries.length) % entries.length; while (entries[next].disabled && next !== active);
        setActive(next);
      } else if (e.key === "Enter" && active >= 0) run(entries[active]);
      else close();
      if (step || e.key === "Enter" || e.key === "Escape") { e.preventDefault(); e.stopPropagation(); }
    };
    window.addEventListener("mousedown", closeOutside, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("mousedown", closeOutside, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  });

  // Keeps the menu inside the window.
  useLayoutEffect(() => {
    if (!menu || !ref.current) return;
    const { offsetWidth, offsetHeight, style } = ref.current;
    style.left = `${Math.max(4, Math.min(menu.x, innerWidth - offsetWidth - 4))}px`;
    style.top = `${Math.max(4, Math.min(menu.y, innerHeight - offsetHeight - 4))}px`;
  }, [menu]);

  if (!menu) return null;
  return (
    <div ref={ref} role="menu" data-no-drag
      // A click must not take the focus, and the selection, from the field.
      onMouseDown={(e) => e.preventDefault()}
      className="fixed z-[60] min-w-[200px] rounded-lg border border-border bg-card py-1 shadow-xl select-none">
      {menu.groups.map((group, index) => (
        <div key={index} className={cn(index > 0 && "mt-1 border-t border-border/60 pt-1")}>
          {group.map((entry) => (
            <button key={entry.label} role="menuitem" disabled={entry.disabled} tabIndex={-1}
              onMouseEnter={() => setActive(entries.indexOf(entry))} onClick={() => run(entry)}
              className={cn("flex w-full items-center justify-between gap-6 px-3 py-1.5 text-left text-[12px] text-foreground/90 disabled:text-muted-foreground/40",
                !entry.disabled && entries[active] === entry && "bg-accent text-foreground")}>
              <span>{t(entry.label)}</span>
              {entry.shortcut && <span className="text-[11px] text-muted-foreground/60">{entry.shortcut}</span>}
            </button>
          ))}
        </div>
      ))}
    </div>
  );
}
