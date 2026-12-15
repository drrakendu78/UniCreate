import { useEffect, useLayoutEffect, useState } from "react";
import { useManifestStore } from "@/stores/manifest-store";
import { useToastStore } from "@/stores/toast-store";
import { useAuthSessionStore } from "@/stores/auth-session-store";
import { useHistoryStore } from "@/stores/history-store";
import { StepperHeader } from "@/components/StepperHeader";
import { Home } from "@/pages/Home";
import { StepInstaller } from "@/pages/StepInstaller";
import { StepMetadata } from "@/pages/StepMetadata";
import { StepReview } from "@/pages/StepReview";
import { StepSubmit } from "@/pages/StepSubmit";
import { Settings } from "@/pages/Settings";
import type { AppUpdateInfo, PolicyConfig } from "@/lib/types";
import { CheckCircle2, AlertCircle, Info, X, Minus, Square, Copy, Download, Settings as SettingsIcon } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ProfileButton } from "@/components/ProfileButton";
import { ContextMenu } from "@/components/ContextMenu";
import { ResizeBorders } from "@/components/ResizeBorders";
import { currentLanguage, useSettingsStore } from "@/stores/settings-store";
import { translate, useT } from "@/lib/i18n";
import { errorText } from "@/lib/backend-errors";
import { cn } from "@/lib/utils";
import logoMarkUrl from "@/assets/logo-mark.png";

const appWindow = getCurrentWindow();
const DISMISSED_UPDATE_VERSION_KEY = "unicreate-dismissed-update-version";
const PENDING_UPDATE_KEY = "unicreate-pending-update";

interface PendingUpdate {
  downloadUrl: string;
  fileName: string;
  latestVersion: string;
}

/** Starts the updater, which waits until this window is closed. */
async function installUpdate({ downloadUrl, fileName, latestVersion }: PendingUpdate) {
  await invoke("start_silent_update", { downloadUrl, fileName });
  localStorage.setItem(DISMISSED_UPDATE_VERSION_KEY, latestVersion);
  await appWindow.close().catch(() => {});
}

function Toasts() {
  const { toasts, removeToast } = useToastStore();
  if (!toasts.length) return null;

  return (
    <div className="fixed bottom-4 right-4 z-50 flex flex-col gap-2 max-w-sm">
      {toasts.map((toast) => (
        <div
          key={toast.id}
          className="flex items-center gap-2.5 rounded-lg border border-border bg-card px-4 py-3 shadow-lg animate-slide-in"
        >
          {toast.type === "success" && <CheckCircle2 className="h-4 w-4 text-emerald-500 shrink-0" />}
          {toast.type === "error" && <AlertCircle className="h-4 w-4 text-destructive shrink-0" />}
          {toast.type === "info" && <Info className="h-4 w-4 text-primary shrink-0" />}
          <span className="text-[12px] text-foreground/80 flex-1">{toast.message}</span>
          <button onClick={() => removeToast(toast.id)} className="text-muted-foreground/30 hover:text-foreground transition-colors shrink-0">
            <X className="h-3 w-3" />
          </button>
        </div>
      ))}
    </div>
  );
}

/** Follows every way to maximize and restore the window, such as a keyboard shortcut. */
function useMaximized(): boolean {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    const update = () => { appWindow.isMaximized().then(setMaximized).catch(() => {}); };
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);
  return maximized;
}

function TitleBar({ maximized }: { maximized: boolean }) {
  const t = useT();
  const currentStep = useManifestStore((s) => s.currentStep);
  const isHome = currentStep === "home" || currentStep === "settings";

  return (
    <header
      className="flex h-10 shrink-0 items-center border-b border-border/60 select-none"
      onMouseDown={(e) => {
        if ((e.target as HTMLElement).closest("[data-no-drag]")) return;
        appWindow.startDragging();
      }}
      onDoubleClick={(e) => {
        if ((e.target as HTMLElement).closest("[data-no-drag]")) return;
        appWindow.toggleMaximize();
      }}
    >
      {/* Left: Logo + App name */}
      <div className="flex items-center gap-2 pl-3.5 pr-4">
        <img src={logoMarkUrl} alt="UniCreate" className="h-5 w-5 object-contain" />
        <span className="text-[12px] font-semibold tracking-tight text-foreground/80">UniCreate</span>
        <span className="text-[10px] text-muted-foreground/50 font-medium">v{__APP_VERSION__}</span>
      </div>

      {/* Center: Stepper (when not home) */}
      <div className="flex-1 flex items-center justify-center">
        {!isHome && <StepperHeader />}
      </div>

      {/* Settings + Profile */}
      <button
        onClick={() => useManifestStore.getState().setStep(
          useManifestStore.getState().currentStep === "settings" ? "home" : "settings"
        )}
        className="flex h-7 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-md px-2 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground mr-1"
        data-no-drag
        title={t("settings.label")}
      >
        <SettingsIcon className="h-3.5 w-3.5" />
        <span className={cn("text-[11px] font-medium", !isHome && "hidden min-[950px]:inline")}>{t("settings.label")}</span>
      </button>
      <ProfileButton />

      {/* Right: Window controls */}
      <div className="flex items-center" data-no-drag>
        <button
          onClick={() => appWindow.minimize()}
          className="flex h-10 w-11 items-center justify-center text-muted-foreground hover:bg-accent hover:text-foreground transition-colors"
        >
          <Minus className="h-3.5 w-3.5" />
        </button>
        <button
          onClick={() => appWindow.toggleMaximize()}
          className="flex h-10 w-11 items-center justify-center text-muted-foreground hover:bg-accent hover:text-foreground transition-colors"
        >
          {maximized ? <Copy className="h-3 w-3" /> : <Square className="h-3 w-3" />}
        </button>
        <button
          onClick={() => appWindow.close()}
          className="flex h-10 w-11 items-center justify-center text-muted-foreground hover:bg-red-500 hover:text-white transition-colors"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </header>
  );
}

function AppUpdatePopup({
  info,
  onLater,
  onPrimaryAction,
  isApplying,
}: {
  info: AppUpdateInfo;
  onLater: () => void;
  onPrimaryAction: () => void;
  isApplying: boolean;
}) {
  const t = useT();
  const publishedLabel = info.publishedAt
    ? new Date(info.publishedAt).toLocaleDateString()
    : null;
  const notes = info.releaseNotes?.trim();

  return (
    <div className="pointer-events-none fixed bottom-4 left-4 z-40 w-[min(30rem,calc(100vw-2rem))]">
      <div className="pointer-events-auto rounded-xl border border-primary/20 bg-card/95 p-4 shadow-2xl backdrop-blur animate-slide-in">
        <div className="flex items-start justify-between gap-3">
          <div>
            <h3 className="text-[13px] font-semibold text-foreground">{t("update.available")}</h3>
            <p className="mt-1 text-[12px] text-muted-foreground">
              {t("update.isAvailable", { v: info.latestVersion })}
              {publishedLabel ? ` (${publishedLabel})` : ""}
            </p>
            <p className="mt-1 text-[11px] text-muted-foreground/90">
              {t("update.currentVersion", { v: info.currentVersion })}
            </p>
            {info.downloadName && (
              <p className="mt-1 text-[11px] text-muted-foreground/90">
                {t("update.installer", { n: info.downloadName })}
              </p>
            )}
          </div>
          <button
            onClick={onLater}
            disabled={isApplying}
            className="rounded-md p-1.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
            aria-label={t("update.close")}
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>

        {notes && (
          <div className="mt-3 max-h-28 overflow-y-auto rounded-lg border border-border/70 bg-secondary/20 p-2.5 text-[11px] text-foreground/80 whitespace-pre-wrap">
            {notes}
          </div>
        )}

        <div className="mt-3 flex items-center justify-end gap-2">
          <button
            onClick={onLater}
            disabled={isApplying}
            className="h-8 rounded-md border border-border px-3 text-[12px] font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            {t("update.later")}
          </button>
          <button
            onClick={onPrimaryAction}
            disabled={isApplying}
            className="flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-[12px] font-medium text-white transition-all hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-60"
          >
            <Download className="h-3.5 w-3.5" />
            {isApplying ? t("update.updating") : t("update.update")}
          </button>
        </div>
      </div>
    </div>
  );
}

function App() {
  const maximized = useMaximized();
  const currentStep = useManifestStore((s) => s.currentStep);
  const isHome = currentStep === "home" || currentStep === "settings";
  const addToast = useToastStore((s) => s.addToast);
  const [appUpdateInfo, setAppUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [isApplyingUpdate, setIsApplyingUpdate] = useState(false);

  // Picks the fonts for the language: Japanese and Chinese share characters that are drawn differently.
  const language = useSettingsStore(currentLanguage);
  useLayoutEffect(() => { document.documentElement.lang = language; }, [language]);

  // Apply enterprise policy config on startup
  useEffect(() => {
    invoke<PolicyConfig | null>("read_policy_config").then((policy) => {
      if (!policy) return;
      const s = useSettingsStore.getState();
      if (policy.neverSaveSession) s.setNeverSaveSession(true);
      if (policy.ephemeralTimeoutMinutes !== null) s.setEphemeralTimeoutMinutes(policy.ephemeralTimeoutMinutes);
      if (policy.proxyUrl !== null) s.setProxyUrl(policy.proxyUrl);
      if (policy.autoCheckUpdates === false) s.setAutoCheckUpdates(false);
      if (policy.language) s.setLanguage(policy.language);
    }).catch(() => {});
  }, []);

  // Sync history store active user with auth session
  const savedSessionUser = useAuthSessionStore((s) => s.savedSessionUser);
  const setActiveUser = useHistoryStore((s) => s.setActiveUser);
  useEffect(() => {
    setActiveUser(savedSessionUser);
  }, [savedSessionUser, setActiveUser]);

  // Ctrl+Enter keyboard shortcut
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key === "Enter") {
        const btn = document.querySelector("[data-action='primary']") as HTMLButtonElement;
        if (btn && !btn.disabled) {
          e.preventDefault();
          btn.click();
        }
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  // Sync proxy setting to backend on app start
  const proxyUrl = useSettingsStore((s) => s.proxyUrl);
  useEffect(() => {
    invoke("set_proxy", { url: proxyUrl }).catch(() => {});
  }, [proxyUrl]);

  const autoCheckUpdates = useSettingsStore((s) => s.autoCheckUpdates);

  useEffect(() => {
    if (!autoCheckUpdates) return;
    let cancelled = false;

    invoke<AppUpdateInfo>("check_app_update").then((info) => {
      const dismissedVersion = localStorage.getItem(DISMISSED_UPDATE_VERSION_KEY);
      if (!cancelled && info.hasUpdate && dismissedVersion !== info.latestVersion) setAppUpdateInfo(info);
    }).catch(() => {}); // Failures are ignored to keep startup resilient.
    return () => { cancelled = true; };
  }, [autoCheckUpdates]);

  // Resume a pending update after the user restarted the app as admin.
  // PENDING_UPDATE_KEY is set just before calling restart_as_admin in openUpdateAction.
  // Once we're back with elevated privileges, we kick off start_silent_update directly.
  useEffect(() => {
    let cancelled = false;
    (async () => {
      const pending: PendingUpdate | null = JSON.parse(localStorage.getItem(PENDING_UPDATE_KEY) ?? "null");
      if (!pending) return;

      const isAdmin = await invoke<boolean>("is_running_as_admin").catch(() => false);
      if (cancelled) return;

      // Always clear the flag once: avoids an infinite restart loop if anything fails.
      localStorage.removeItem(PENDING_UPDATE_KEY);

      if (!isAdmin) return; // elevation refused or failed: give up silently

      try {
        await installUpdate(pending);
      } catch (e) {
        addToast(translate("update.failed", { error: errorText(e) }), "error");
      }
    })();
    return () => { cancelled = true; };
  }, [addToast]);

  // The updater has no window: when an update fails it starts the app again and passes
  // the reason, which is reported here.
  useEffect(() => {
    invoke<string | null>("take_update_error")
      .then((reason) => {
        if (!reason) return;
        // The version was marked as handled when the update started: offer it again.
        localStorage.removeItem(DISMISSED_UPDATE_VERSION_KEY);
        // Shown while the app is still starting: leave it up long enough to be read.
        addToast(translate("update.failed", { error: errorText(reason) }), "error", 15000);
      })
      .catch(() => {});
  }, [addToast]);

  const dismissUpdatePopup = () => {
    if (appUpdateInfo) {
      localStorage.setItem(DISMISSED_UPDATE_VERSION_KEY, appUpdateInfo.latestVersion);
    }
    setAppUpdateInfo(null);
  };

  const openUpdateAction = async () => {
    if (!appUpdateInfo) return;
    const { downloadUrl, downloadName, latestVersion } = appUpdateInfo;
    if (!downloadUrl || !downloadName) {
      addToast(translate("update.noInstaller"), "error");
      return;
    }
    const update: PendingUpdate = { downloadUrl, fileName: downloadName, latestVersion };

    setIsApplyingUpdate(true);

    // Windows installer-detection heuristic forces UAC elevation for any .exe whose
    // name contains "updater" / "setup". Launching the updater from a non-admin
    // process fails with ERROR_ELEVATION_REQUIRED (740). To avoid this, we restart
    // the app as admin first, persist the update info, and resume the install on
    // next boot (see the useEffect that reads PENDING_UPDATE_KEY).
    const isAdmin = await invoke<boolean>("is_running_as_admin").catch(() => true);
    if (!isAdmin) {
      localStorage.setItem(PENDING_UPDATE_KEY, JSON.stringify(update));
      addToast(translate("update.restarting"), "info");
      try {
        await invoke("restart_as_admin");
        // App closes after this call.
      } catch (e) {
        localStorage.removeItem(PENDING_UPDATE_KEY);
        setIsApplyingUpdate(false);
        addToast(translate("update.restartFailed", { error: errorText(e) }), "error");
      }
      return;
    }

    try {
      await installUpdate(update);
    } catch (e) {
      setIsApplyingUpdate(false);
      addToast(translate("update.failed", { error: errorText(e) }), "error");
    }
  };

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden bg-background rounded-lg">
      <TitleBar maximized={maximized} />

      <main className="flex-1 overflow-y-auto">
        <div
          className={`mx-auto max-w-2xl px-6 animate-fade-in ${isHome ? "pt-1 pb-4" : "py-10"}`}
          key={currentStep}
        >
          {currentStep === "home" && <Home />}
          {currentStep === "settings" && <Settings />}
          {currentStep === "installer" && <StepInstaller />}
          {currentStep === "metadata" && <StepMetadata />}
          {currentStep === "review" && <StepReview />}
          {currentStep === "submit" && <StepSubmit />}
        </div>
      </main>

      {appUpdateInfo && (
        <AppUpdatePopup
          info={appUpdateInfo}
          onLater={dismissUpdatePopup}
          onPrimaryAction={openUpdateAction}
          isApplying={isApplyingUpdate}
        />
      )}

      <Toasts />
      <ContextMenu />
      {!maximized && <ResizeBorders />}
    </div>
  );
}

export default App;
