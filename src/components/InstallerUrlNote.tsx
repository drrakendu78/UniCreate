import { invoke } from "@tauri-apps/api/core";
import { AlertTriangle, Info, Loader2, RefreshCw } from "lucide-react";
import { useState } from "react";
import { useManifestStore } from "@/stores/manifest-store";
import { useToastStore } from "@/stores/toast-store";
import { translate, useT } from "@/lib/i18n";
import { errorText } from "@/lib/backend-errors";
import type { InstallerEntry } from "@/lib/types";

/** What became of a URL that always leads to the latest version. */
export function InstallerUrlNote({ installer, index }: { installer: InstallerEntry; index: number }) {
  const { updateInstaller, isAnalyzing, setIsAnalyzing } = useManifestStore();
  const addToast = useToastStore((s) => s.addToast);
  const [refreshing, setRefreshing] = useState(false);
  const t = useT();

  const refresh = async () => {
    setRefreshing(true); setIsAnalyzing(true);
    try {
      const { installerUrl, installerSha256, signatureSha256, originalUrl, urlMayChange } =
        await invoke<InstallerEntry>("refresh_installer", { entry: installer });
      // The list and the arguments may have been edited meanwhile.
      const { installers } = useManifestStore.getState().manifest;
      const at = [index, ...installers.keys()].find((i) =>
        installers[i]?.installerUrl === installer.installerUrl
        && installers[i].installerSha256 === installer.installerSha256
        && installers[i].architecture === installer.architecture);
      if (at === undefined) return;
      updateInstaller(at, {
        ...installers[at], installerUrl, installerSha256, signatureSha256, originalUrl, urlMayChange,
      });
      const changed = installerSha256 !== installer.installerSha256;
      addToast(translate(changed ? "installer.hashChanged" : "installer.hashUnchanged"), changed ? "info" : "success");
    } catch (e) { addToast(errorText(e), "error"); }
    finally { setRefreshing(false); setIsAnalyzing(false); }
  };

  if (installer.originalUrl) {
    return (
      <p className="flex items-start gap-1.5 text-[11px] text-muted-foreground">
        <Info className="mt-0.5 h-3 w-3 shrink-0" />
        <span className="min-w-0 break-words">{t("installer.latestResolved", { url: installer.originalUrl })}</span>
      </p>
    );
  }
  if (!installer.urlMayChange) return null;
  return (
    <div className="space-y-1.5">
      <p className="flex items-start gap-1.5 text-[11px] text-amber-400">
        <AlertTriangle className="mt-0.5 h-3 w-3 shrink-0 text-amber-500" />{t("installer.urlMayChange")}
      </p>
      <button
        onClick={() => void refresh()}
        disabled={isAnalyzing}
        className="flex items-center gap-1.5 rounded-md border border-border px-2 py-1 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:cursor-not-allowed disabled:opacity-40"
      >
        {refreshing ? <Loader2 className="h-3 w-3 animate-spin" /> : <RefreshCw className="h-3 w-3" />}
        {t(refreshing ? "installer.downloading" : "installer.refreshHash")}
      </button>
    </div>
  );
}
