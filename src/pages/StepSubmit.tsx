import { useState, useEffect } from "react";
import { useManifestStore } from "@/stores/manifest-store";
import { useHistoryStore } from "@/stores/history-store";
import { useToastStore } from "@/stores/toast-store";
import { useAuthSessionStore } from "@/stores/auth-session-store";
import { useSubmissionChecks } from "@/hooks/use-submission-checks";
import { SubmissionChecklist } from "@/components/SubmissionChecklist";
import { invoke } from "@tauri-apps/api/core";
import { cn } from "@/lib/utils";
import type { GitHubUser, OutdatedUrl } from "@/lib/types";
import {
  ArrowLeft, Send, Loader2, ExternalLink, CheckCircle2,
  AlertCircle, Github, Package, FileCode, RotateCcw,
} from "lucide-react";
import { useT } from "@/lib/i18n";
import { errorText, isSignedOut } from "@/lib/backend-errors";

export function StepSubmit() {
  const { manifest, generatedYaml, setStep, isSubmitting, setIsSubmitting, reset, isUpdate } = useManifestStore();
  const addSubmission = useHistoryStore((s) => s.addSubmission);
  const addToast = useToastStore((s) => s.addToast);
  const {
    activeSessionToken: token,
    savedSessionUser: githubUser,
    hasSavedSession,
    setSession,
    signOut,
    touchEphemeralSession,
    setSignInOpen,
  } = useAuthSessionStore();

  const t = useT();
  const [prUrl, setPrUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [isChecking, setIsChecking] = useState(false);
  const checks = useSubmissionChecks(githubUser);

  // The files are not saved: after a restart on this page, the previous one generates them again.
  useEffect(() => {
    if (useManifestStore.getState().generatedYaml.length === 0) setStep("review");
  }, [setStep]);

  // The account of the saved session is unknown when GitHub could not be reached at the start.
  useEffect(() => {
    if (!token || githubUser) return;
    let cancelled = false;
    invoke<GitHubUser>("authenticate_github", { token })
      .then((user) => { if (!cancelled) setSession(token, user.login, user.avatarUrl, hasSavedSession); })
      .catch(() => { if (!cancelled) void signOut(); });
    return () => { cancelled = true; };
  }, [token, githubUser, hasSavedSession, setSession, signOut]);

  const handleDisconnect = async () => {
    await signOut();
    addToast(t("session.disconnected"), "info");
  };

  /** The file of a "latest version" URL may have been replaced since it was hashed. */
  const findOutdatedInstaller = async (): Promise<string | null> => {
    setIsChecking(true);
    try {
      const found = await invoke<OutdatedUrl[]>("find_changed_installers", { yamlFiles: generatedYaml });
      const failed = found.find((installer) => installer.error);
      if (failed) return t("submit.checkFailed", { url: failed.url, error: errorText(failed.error) });
      return found.length > 0 ? t("submit.installerChanged", { urls: found.map((f) => f.url).join(" ") }) : null;
    } catch (e) { return errorText(e); }
    finally { setIsChecking(false); }
  };

  const handleSubmit = async () => {
    if (!token) return;
    touchEphemeralSession();

    setIsSubmitting(true); setError(null);
    const outdated = await findOutdatedInstaller();
    if (outdated) {
      setError(outdated);
      addToast(t("submit.prFailedToast"), "error");
      setIsSubmitting(false);
      return;
    }
    try {
      const url = await invoke<string>("submit_manifest", {
        token, yamlFiles: generatedYaml,
        packageId: manifest.packageIdentifier, version: manifest.packageVersion,
        isUpdate, confirmations: checks.confirmations,
      });
      setPrUrl(url);
      const now = new Date().toISOString();
      addSubmission({
        packageId: manifest.packageIdentifier, version: manifest.packageVersion,
        prUrl: url, date: now, user: githubUser || "",
      });
      // Audit log
      invoke("write_audit_log", {
        entry: `[${now}] user=${githubUser || "unknown"} package=${manifest.packageIdentifier} version=${manifest.packageVersion} pr=${url} type=${isUpdate ? "update" : "new"}`,
      }).catch(() => {});
      addToast(t("submit.prCreatedToast"), "success");
    } catch (e) {
      setError(errorText(e));
      if (isSignedOut(e)) {
        await signOut();
        addToast(t("session.expired"), "info");
      } else {
        addToast(t("submit.prFailedToast"), "error");
        checks.recheck();
      }
    } finally {
      setIsSubmitting(false);
    }
  };

  if (prUrl) {
    return (
      <div className="flex flex-col items-center justify-center py-20 animate-scale-in">
        <div className="flex h-14 w-14 items-center justify-center rounded-full bg-emerald-500/10 mb-5">
          <CheckCircle2 className="h-7 w-7 text-emerald-500" />
        </div>
        <h2 className="text-xl font-semibold tracking-tight">{t("submit.prCreated")}</h2>
        <p className="mt-2 text-[13px] text-muted-foreground">
          <span className="font-medium text-foreground">{manifest.packageIdentifier}</span> v{manifest.packageVersion}
        </p>
        <div className="mt-8 flex items-center gap-3">
          <a href={prUrl} target="_blank" rel="noopener noreferrer"
            className="flex items-center gap-2 rounded-lg bg-primary px-5 py-2.5 text-[13px] font-medium text-white transition-all hover:brightness-110">
            <ExternalLink className="h-3.5 w-3.5" />{t("submit.viewOnGithub")}
          </a>
          <button onClick={() => { reset(); setPrUrl(null); }}
            className="flex items-center gap-2 rounded-lg border border-border px-4 py-2.5 text-[13px] font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground">
            <RotateCcw className="h-3.5 w-3.5" />{t("submit.newManifest")}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <div className="flex items-start justify-between gap-6">
        <div>
          <div className="flex items-center gap-2 text-xs font-medium text-muted-foreground mb-2"><span>{t("submit.step")}</span></div>
          <h2 className="text-xl font-semibold tracking-tight">{t("submit.title")}</h2>
          <p className="mt-1.5 text-[13px] text-muted-foreground leading-relaxed">
            {t("submit.desc")}
          </p>
        </div>
        {githubUser ? (
          <div className="flex shrink-0 items-center gap-3 rounded-lg border border-emerald-500/15 bg-emerald-500/8 px-3 py-2 animate-fade-in">
            <span className="flex items-center gap-2 whitespace-nowrap text-[12px] font-medium text-emerald-400">
              <CheckCircle2 className="h-3.5 w-3.5 text-emerald-500" />
              <span>{t("submit.connectedAs")} <strong>{githubUser}</strong></span>
            </span>
            <button onClick={handleDisconnect} className="whitespace-nowrap text-[11px] text-muted-foreground hover:text-foreground transition-colors">{t("submit.disconnect")}</button>
          </div>
        ) : (
          <button onClick={() => setSignInOpen(true)} className="flex h-9 shrink-0 items-center gap-2 whitespace-nowrap rounded-lg bg-[#24292e] px-3.5 text-[12px] font-medium text-white transition-all hover:bg-[#2f363d]">
            <Github className="h-3.5 w-3.5" />{t("submit.signIn")}
          </button>
        )}
      </div>

      <SubmissionChecklist checks={checks} githubUser={githubUser} disabled={isSubmitting} />

      <section className="rounded-xl border border-border bg-card/50 p-5 space-y-3">
        <h3 className="text-[11px] font-bold uppercase tracking-widest text-muted-foreground">{t("submit.summary")}</h3>
        <div className="grid grid-cols-2 gap-2.5">
          {[
            { label: t("submit.packageId"), value: manifest.packageIdentifier, icon: Package },
            { label: t("submit.version"), value: manifest.packageVersion, icon: Package },
            { label: t("submit.installers"), value: String(manifest.installers.length), icon: Package },
            { label: t("submit.files"), value: String(generatedYaml.length), icon: FileCode },
          ].map((item) => (
            <div key={item.label} className="flex items-center gap-2 rounded-lg bg-secondary/30 px-3 py-2">
              <span className="text-[11px] text-muted-foreground">{item.label}</span>
              <span className="ml-auto text-[12px] font-medium text-foreground">{item.value}</span>
            </div>
          ))}
        </div>
      </section>

      {error && (
        <div className="flex items-start gap-2.5 rounded-lg border border-destructive/20 bg-destructive/5 px-4 py-3 animate-fade-in">
          <AlertCircle className="mt-0.5 h-3.5 w-3.5 text-destructive shrink-0" />
          <p className="text-[12px] text-destructive/80">{error}</p>
        </div>
      )}

      <div className="sticky bottom-0 flex items-center justify-between bg-background/95 backdrop-blur-sm pt-4 pb-2 -mx-6 px-6">
        <button onClick={() => setStep("review")} className="flex items-center gap-1.5 rounded-lg px-4 py-2 text-[13px] font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground">
          <ArrowLeft className="h-3.5 w-3.5" />{t("submit.back")}
        </button>
        <button onClick={handleSubmit} disabled={!githubUser || isSubmitting || !checks.complete} data-action="primary"
          className={cn("flex items-center gap-2 rounded-lg px-5 py-2 text-[13px] font-medium transition-all duration-200", "bg-emerald-600 text-white hover:bg-emerald-500 active:scale-[0.98]", "disabled:cursor-not-allowed disabled:opacity-40")}>
          {isSubmitting ? (<><Loader2 className="h-3.5 w-3.5 animate-spin" />{t(isChecking ? "submit.checkingHashes" : "submit.creatingPr")}</>) : (<><Send className="h-3.5 w-3.5" />{t("submit.submitPr")}</>)}
        </button>
      </div>
    </div>
  );
}
