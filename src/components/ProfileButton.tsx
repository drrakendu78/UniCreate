import { useEffect, useRef, useState } from "react";
import { useAuthSessionStore } from "@/stores/auth-session-store";
import { useHistoryStore } from "@/stores/history-store";
import { useToastStore } from "@/stores/toast-store";
import { useDeviceFlow } from "@/hooks/use-device-flow";
import type { GitHubUser, SubmissionEntry } from "@/lib/types";
import { invoke } from "@tauri-apps/api/core";
import { cn } from "@/lib/utils";
import {
  Github, LogOut, RefreshCw, Loader2, Copy, Check,
  ExternalLink, X, Lock, Unlock,
} from "lucide-react";
import { translate, useT } from "@/lib/i18n";
import { errorText, isSignedOut } from "@/lib/backend-errors";
import { useSettingsStore } from "@/stores/settings-store";

function Avatar({ url, user, className }: { url: string | null; user: string; className: string }) {
  return url ? (
    <img src={url} alt="" className={cn("rounded-full object-cover", className)} />
  ) : (
    <div className={cn("flex items-center justify-center rounded-full bg-primary/15 font-bold text-primary", className)}>
      {user.charAt(0).toUpperCase()}
    </div>
  );
}

export function ProfileButton() {
  const {
    activeSessionToken,
    savedSessionUser,
    savedSessionAvatar,
    hasSavedSession,
    setSession,
    signOut,
    touchEphemeralSession,
    signInOpen: showAuthModal,
    setSignInOpen: setShowAuthModal,
  } = useAuthSessionStore();
  const { mergeRecoveredSubmissions } = useHistoryStore();
  const addToast = useToastStore((s) => s.addToast);

  const t = useT();
  const neverSaveSession = useSettingsStore((s) => s.neverSaveSession);
  const [showDropdown, setShowDropdown] = useState(false);
  const [rememberSession, setRememberSession] = useState(!neverSaveSession);
  const [isRecovering, setIsRecovering] = useState(false);

  const dropdownRef = useRef<HTMLDivElement>(null);
  const df = useDeviceFlow(!neverSaveSession && rememberSession);

  // Load saved session on mount
  useEffect(() => {
    let mounted = true;
    const loadSavedSession = async () => {
      const token = await invoke<string | null>("get_github_token").catch(() => null);
      if (!mounted || !token) return;
      setSession(token, null, null, true);
      const user = await invoke<GitHubUser>("authenticate_github", { token }).catch(() => null);
      if (mounted && user) setSession(token, user.login, user.avatarUrl, true);
    };
    void loadSavedSession();
    return () => { mounted = false; };
  }, [setSession]);

  // Ends a session that is not saved after some time, and at once when the window is shown again
  // (after Win+L, sleep, etc.).
  useEffect(() => {
    const lock = () => {
      const session = useAuthSessionStore.getState();
      if (!session.isEphemeralSessionExpired()) return;
      session.clearSession();
      addToast(translate("session.locked"), "info");
    };
    const timer = setInterval(lock, 5000);
    document.addEventListener("visibilitychange", lock);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", lock);
    };
  }, [addToast]);

  // Close dropdown on outside click
  useEffect(() => {
    if (!showDropdown) return;
    const handler = (e: MouseEvent) => {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) setShowDropdown(false);
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [showDropdown]);

  const closeAuthModal = () => {
    df.cancel();
    setShowAuthModal(false);
  };

  const handleDisconnect = async () => {
    setShowDropdown(false);
    await signOut();
    addToast(t("session.disconnected"), "info");
  };

  const handleRecoverPrs = async () => {
    if (!activeSessionToken) return;
    setIsRecovering(true);
    try {
      const recovered = await invoke<SubmissionEntry[]>("fetch_unicreate_recent_prs", { token: activeSessionToken, limit: 10 });
      await mergeRecoveredSubmissions(recovered, 10);
      touchEphemeralSession();
      addToast(recovered.length ? t("profile.prsRecovered", { n: recovered.length }) : t("profile.noPrs"), recovered.length ? "success" : "info");
    } catch (e) {
      if (isSignedOut(e)) {
        await signOut();
        addToast(t("session.expired"), "info");
      } else {
        addToast(t("profile.recoverFailed", { error: errorText(e) }), "error");
      }
    } finally {
      setIsRecovering(false);
    }
  };

  const isConnected = !!activeSessionToken && !!savedSessionUser;

  return (
    <>
      <div className="relative flex shrink-0 items-center mr-1" data-no-drag ref={dropdownRef}>
        {isConnected ? (
          <button
            onClick={() => setShowDropdown(!showDropdown)}
            className="flex h-7 w-7 items-center justify-center rounded-full ring-1 ring-border/60 hover:ring-primary/40 transition-all overflow-hidden"
            title={`@${savedSessionUser}`}
          >
            <Avatar url={savedSessionAvatar} user={savedSessionUser} className="h-7 w-7 text-[11px]" />
          </button>
        ) : (
          <button
            onClick={() => setShowAuthModal(true)}
            className="flex h-7 items-center gap-1.5 whitespace-nowrap rounded-md border border-border px-2 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          >
            <Github className="h-3 w-3" />
            {t("profile.connect")}
          </button>
        )}

        {showDropdown && isConnected && (
          <div className="absolute right-0 top-9 z-50 w-52 rounded-lg border border-border bg-card shadow-xl animate-fade-in">
            <div className="flex items-center gap-2.5 border-b border-border/60 px-3 py-2.5">
              <Avatar url={savedSessionAvatar} user={savedSessionUser} className="h-8 w-8 text-[12px]" />
              <div className="min-w-0">
                <p className="truncate text-[12px] font-semibold text-foreground">@{savedSessionUser}</p>
                <p className="text-[10px] text-muted-foreground">{hasSavedSession ? t("profile.savedSession") : t("profile.ephemeralSession", { n: useSettingsStore.getState().ephemeralTimeoutMinutes })}</p>
              </div>
            </div>
            <div className="py-1">
              <button
                onClick={() => { setShowDropdown(false); void handleRecoverPrs(); }}
                disabled={isRecovering}
                className="flex w-full items-center gap-2 px-3 py-2 text-[12px] text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:opacity-50"
              >
                <RefreshCw className={cn("h-3.5 w-3.5", isRecovering && "animate-spin")} />
                {isRecovering ? t("profile.recovering") : t("profile.recoverPrs")}
              </button>
              <button
                onClick={handleDisconnect}
                className="flex w-full items-center gap-2 px-3 py-2 text-[12px] text-muted-foreground transition-colors hover:bg-accent hover:text-destructive"
              >
                <LogOut className="h-3.5 w-3.5" />
                {t("profile.disconnect")}
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Auth Modal */}
      {showAuthModal && (
        <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/60 p-4" data-no-drag>
          <div className="w-full max-w-md rounded-xl border border-border bg-card p-5 shadow-2xl">
            <div className="mb-4 flex items-center justify-between">
              <div className="flex items-center gap-3">
                <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-[#24292e]">
                  <Github className="h-4 w-4 text-white" />
                </div>
                <div>
                  <h3 className="text-[13px] font-semibold">{t("profile.signIn")}</h3>
                  <p className="text-[11px] text-muted-foreground">{t("profile.deviceFlow")}</p>
                </div>
              </div>
              <button onClick={closeAuthModal} className="rounded-md p-1.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground">
                <X className="h-3.5 w-3.5" />
              </button>
            </div>

            {df.flow && df.polling ? (
              <div className="space-y-3 animate-fade-in">
                <div className="space-y-2 rounded-lg border border-primary/20 bg-primary/5 p-4">
                  <p className="text-[12px] text-muted-foreground">{t("profile.enterCode")}</p>
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-mono text-lg font-bold tracking-[0.2em] text-foreground">{df.flow.userCode}</span>
                    <button onClick={df.copyCode} className="rounded-md p-1.5 text-muted-foreground transition-colors hover:bg-accent hover:text-foreground">
                      {df.copied ? <Check className="h-4 w-4 text-emerald-500" /> : <Copy className="h-4 w-4" />}
                    </button>
                  </div>
                  <div className="flex items-center gap-2 text-[11px] text-muted-foreground">
                    <Loader2 className="h-3 w-3 animate-spin" />
                    {t("profile.waiting")}
                  </div>
                </div>
                <button onClick={df.reopenGitHub} className="flex h-9 w-full items-center justify-center gap-2 rounded-lg border border-border text-[13px] font-medium transition-all hover:bg-accent hover:text-foreground">
                  <ExternalLink className="h-3.5 w-3.5" />
                  {t("profile.openGithub")}
                </button>
                <button onClick={closeAuthModal} className="flex h-8 w-full items-center justify-center text-[12px] text-muted-foreground transition-colors hover:text-foreground">
                  {t("profile.cancel")}
                </button>
              </div>
            ) : (
              <div className="space-y-3">
                <button onClick={df.start} className="flex h-10 w-full items-center justify-center gap-2.5 rounded-lg bg-[#24292e] text-[13px] font-medium text-white transition-all hover:bg-[#2f363d]">
                  <Github className="h-4 w-4" />
                  {t("profile.signIn")}
                </button>
                {!neverSaveSession && (
                  <div className="flex items-center justify-center">
                    <label className="flex cursor-pointer items-center gap-1.5">
                      <input type="checkbox" checked={rememberSession} onChange={(e) => setRememberSession(e.target.checked)} className="h-3 w-3 rounded border-border accent-primary" />
                      <span className="flex items-center gap-1 text-[11px] text-muted-foreground">
                        {rememberSession ? <Lock className="h-2.5 w-2.5" /> : <Unlock className="h-2.5 w-2.5" />}
                        {t("profile.remember")}
                      </span>
                    </label>
                  </div>
                )}
              </div>
            )}

            {df.error && <p className="mt-3 text-[12px] text-destructive">{df.error}</p>}
          </div>
        </div>
      )}
    </>
  );
}
