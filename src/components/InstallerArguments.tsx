import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle, Info } from "lucide-react";
import { useManifestStore } from "@/stores/manifest-store";
import { useT } from "@/lib/i18n";
import type { TranslationKey } from "@/lib/i18n";
import type { InstallerEntry, InstallerSwitches, Scope } from "@/lib/types";

const rows: { key: keyof InstallerSwitches; label: TranslationKey; always?: boolean }[] = [
  { key: "silent", label: "installer.silent", always: true },
  { key: "silentWithProgress", label: "installer.silentWithProgress", always: true },
  { key: "custom", label: "installer.customArgs", always: true },
  // Only present when they come from the previous version of the package.
  { key: "interactive", label: "installer.interactive" },
  { key: "installLocation", label: "installer.installLocation" },
  { key: "log", label: "installer.log" },
  { key: "upgrade", label: "installer.upgrade" },
  { key: "repair", label: "installer.repair" },
];

const started = ["exe", "inno", "nullsoft", "burn", "msi", "wix"];
const field = "h-7 w-full rounded-md border border-border bg-background/50 px-2 text-[11px] focus:border-primary/50 focus:outline-none focus:ring-1 focus:ring-primary/20 transition-all";

/** Scope and arguments of an added installer, as they are written to the manifest. */
export function InstallerArguments({ installer, index }: { installer: InstallerEntry; index: number }) {
  const updateInstaller = useManifestStore((s) => s.updateInstaller);
  const t = useT();
  const switches = installer.installerSwitches;

  // Fonts, portable programs and MSIX packages are not started with arguments.
  if (!switches && !started.includes(installer.nestedInstallerType || installer.installerType)) return null;

  const changeScope = async (scope: Scope | null) => {
    updateInstaller(index, await invoke<InstallerEntry>("set_installer_scope", { entry: installer, scope }));
  };

  const changeSwitch = (key: keyof InstallerSwitches, value: string) => {
    updateInstaller(index, {
      ...installer,
      installerSwitches: { ...switches, [key]: value },
      switchNote: installer.switchNote === "guessed" ? undefined : installer.switchNote,
    });
  };

  return (
    <div className="!mt-2.5 space-y-2 border-t border-border/50 pt-2.5">
      <div className="grid grid-cols-[auto_1fr] items-center gap-x-3 gap-y-1.5">
        <label className="text-[11px] font-medium text-muted-foreground">{t("installer.scope")}</label>
        <select
          value={installer.scope ?? ""}
          onChange={(e) => void changeScope((e.target.value || null) as Scope | null)}
          aria-label={t("installer.scope")}
          className={field}
        >
          <option value="">{t("installer.scopeNone")}</option>
          <option value="user">{t("installer.scopeUser")}</option>
          <option value="machine">{t("installer.scopeMachine")}</option>
        </select>
        {rows.filter((row) => row.always || switches?.[row.key] !== undefined).map((row) => (
          <div key={row.key} className="contents">
            <label className="text-[11px] font-medium text-muted-foreground">{t(row.label)}</label>
            <input
              value={switches?.[row.key] ?? ""}
              onChange={(e) => changeSwitch(row.key, e.target.value)}
              spellCheck={false}
              aria-label={t(row.label)}
              className={`${field} font-mono`}
            />
          </div>
        ))}
      </div>
      {installer.switchNote === "guessed" && (
        <p className="flex items-start gap-1.5 text-[11px] text-amber-400">
          <AlertTriangle className="mt-0.5 h-3 w-3 shrink-0 text-amber-500" />{t("installer.argsGuessed")}
        </p>
      )}
      {installer.switchNote === "noRestartArgument" && (
        <p className="flex items-start gap-1.5 text-[11px] text-muted-foreground">
          <Info className="mt-0.5 h-3 w-3 shrink-0" />{t("installer.argsNoRestart")}
        </p>
      )}
      {!installer.scope && (
        <p className="flex items-start gap-1.5 text-[11px] text-muted-foreground">
          <Info className="mt-0.5 h-3 w-3 shrink-0" />{t("installer.scopeUnknown")}
        </p>
      )}
    </div>
  );
}
